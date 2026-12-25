# Revisione mirata della 0.35, 25/12/2026

**Esito: le correzioni sono dentro, tranne I2** ([sotto](#esito-delle-correzioni)). La revisione aveva trovato un bloccante, B1,
nuovo nella 0.35: un rebase interrotto a metà lasciava senza via d'uscita nell'app; nove importanti, sei nel codice e tre frasi;
venti minori. **Nessuna perdita di lavoro nuova** nelle prove, salvo un caso raro a Cestino spento (minore 13, chiuso); quelle che
la 0.35 dice chiuse lo sono, salvo i casi già in roadmap.

È il passo 5d della 0.35 ([`docs/ROADMAP.md`](../ROADMAP.md)): il diff `v0.34.1..5fee2de3`, 139 file di codice, circa 21.000
righe. Che cosa correggere l'ha deciso Matteo il 25/12/2026. Il resto del documento, dopo gli esiti, descrive `5fee2de3`.

## Esito delle correzioni

| | Esito | Commit |
| :--- | :--- | :--- |
| **B1** | Corretto, e più largo della proposta: anche con `rebase.backend = apply`, dove *Abort* cancellava l'unica copia delle modifiche. *Continue* spento, banner e pannello dicono il vero | `0aa29baf` |
| **I1** | Corretto, anche per *Pull* di *Push Rejected* e *Pull From…*, e per l'aggiornamento dei sottomoduli dopo il pull | `c3894a65` |
| **I2** | **Non entra.** La correzione piccola non ha retto alla sua contro-revisione. Detto nella guida e nei *Known issues*; roadmap, 23 | – |
| **I3** | Corretto | `0aa29baf` |
| **I4** | Corretto | `fdf8fee7` |
| **I5** | Corretto: gli altri worktree sono puliti, chi resta è nominato con il comando per inviare. Ogni stash è contato, non solo l'ultimo | `fdf8fee7` |
| **I6, I7** | Testi corretti; due voci nuove nei *Known issues* | `338f04d4` |
| **I8** | Corretto: il controllo si rifà a ogni apertura | `03c478c2` |
| **I9** | *Push*, *Push To…*, *Pull* e il *Merge* dal menu di un ramo e dalla palette agiscono sul ramo del clic, o su nessuno; il test della CI è certo, più sei nuovi | `683fc5c6` |
| Minori 1 | Corretto | `c3894a65` |
| Minori 2–4 e 6 | Testi corretti | `338f04d4` |
| Minore 5 | Corretto | `338f04d4` |
| Minore 13 | Corretto per il `.gitignore` cambiato e non in stage, o scartando tutto; il resto in roadmap, 13 | `fc04456d` |

**Un rebase di un terminale ancora nel suo hook** (con `rebase.backend = apply`, per tutta la sua durata) è uguale, su disco, a uno
interrotto: git non lascia niente che li distingua. La domanda di *Abort* lo dice prima; se intanto il rebase è andato avanti, *Abort* si ferma e lo dice. Se si conferma lo stesso, le
modifiche vanno fra gli stash e il ramo resta intatto: provato, niente si perde. Il rebase del terminale prosegue senza di loro o, con
`apply`, si può fermare.

**La contro-revisione** (tre agenti che non hanno scritto le correzioni, in due giri) ha cambiato il risultato: ha fermato I2; ha trovato
che il *Merge* legato al ramo era una voce che nessun menu usa più, e quella vera no; che seguendo il comando di *Prune* si poteva
perdere uno stash più vecchio; che con `rebase.backend = apply` il messaggio era falso; e che alcuni test nuovi passavano anche senza
la correzione. Tutto corretto e riprovato.

**Suite complete, una volta, sul codice finale**: Linux 3.848 passati, 0 falliti, 56 ignorati; Windows 3.713 passati, 57 ignorati e un
test fallito, `bisect_mark__e2e_off_with_the_reason_while_a_cherry_pick_is_stopped` (contato due volte: 2 falliti). È una corsa del
test, non dell'app: non aspettava la fine di *Continue*. Con un ritardo messo lì fallisce sempre, alla stessa riga; con l'attesa giusta
passa anche col ritardo (`d33ce823`), e su Windows è stato rilanciato solo lui, con il suo vicino: 2 passati. Clippy pulito sui due nodi
e con il bersaglio macOS.

**Nella finestra vera**, di nuovo: B1 su Linux con un *Cancel* vero durante un hook che non si ferma (domanda, *Abort*, stash presente,
checkout riuscito); I9 su Linux e su Windows (doppio clic su un ramo di 8.000 file, *Push ↑1*: parte solo il checkout). I3 e I5 su Windows con
i loro test, non nella finestra.

**Non verificato**: la suite su macOS, che gira solo nella CI; servizi veri (`gh`, `glab`, ssh).

## Come è stata fatta

- **Un seme di build** per il commit rivisto e uno per la 0.34.1, copiati con reflink per ogni agente: «c'era già» vuol
  dire **eseguito sulla 0.34.1**, salvo dove è detto *letto*.
- **Sei lettori in parallelo**: a fiducia e fetch; b repository annidati e storia; c scarto, Cestino, *Abort* e *Skip*; d la
  finestra; e dipendenze, *Cancel*, processi git; f i testi.
- **32 percorsi nella finestra vera**: g e h su Xvfb (22), io su Windows con `win.sh shot` (10).
- **Cinque contro-revisori nuovi** (u, v, w, x, y) per ogni bloccante e importante: il caso rifatto da zero per smentirlo,
  sulle due versioni, prima di leggere il rapporto del lettore. Nessuno è stato smentito; due sono scesi a minori.
- **Le suite complete non sono state rifatte**: il codice è quello di Linux 3831 e Windows 3697 passati, 0 falliti.

## Riassunto

| | Che cosa | Nuovo nella 0.35 | Correzione |
| :--- | :--- | :---: | :--- |
| **B1** | Un rebase interrotto a metà spegne ogni checkout, e *Continue*, *Skip* e *Abort* falliscono | sì | S, provata |
| **I1** | *Pull* dice *failed* o *cancelled* quando il ramo si è già mosso | sì | S, provata |
| **I2** | Un clone annidato che non c'entra cambia in silenzio l'esito di un merge | sì | rinviata, **M** |
| **I3** | La domanda di *Abort* riscrive un file cancellato, poi *Abort* rifiuta per quel file | sì | S, provata |
| **I4** | Una lettura nuova dei worktree va resa prudente come le altre | sì | S, provata |
| **I5** | *Prune Worktrees* rifiuta e manda in una cartella dove git non funziona | sì | S, in parte provata |
| **I6** | *Known issues* consiglia di chiudere la finestra: è ciò che perde il messaggio di commit | la frase | S, testo |
| **I7** | «A merge Git refuses never costs a file» è falso con `submodule.recurse` | la frase | S, testo |
| **I8** | Due frasi sulla fiducia vanno precisate | le frasi | S, testo e poche righe di codice, provata |
| **I9** | *Push* e *Push To…* cliccati durante un cambio di ramo pubblicano l'altro ramo | no | S, provata |
| | 20 minori | 8, più alcune frasi | [sotto](#minori) |

## Proposta (prima delle correzioni)

**Non rilascerei con B1.** Metterei nella 0.35, in un solo giro con le sue suite:

1. **B1**.
2. **I1, I3, I4, I5** e il minore 1 (una riga, provata): regressioni con correzione piccola.
3. **I2** con una contro-revisione sua. Se non entra, va detto nella guida e
   nei *Known issues*.
4. **I9**, con il suo test reso certo: è il motivo per cui la CI di `b3f626f5` è rossa su Windows.
5. **I testi**: I6, I7, I8 e i minori 2–6.

Il resto va dopo: è in [`docs/ROADMAP.md`](../ROADMAP.md), *I minori della revisione mirata della 0.35*. Dopo le correzioni:
suite completa sui due nodi (cambia codice), e B1 di nuovo nella finestra vera.

## Bloccante

### B1. Un rebase interrotto a metà spegne ogni checkout, e niente nell'app lo chiude

- **Dove**: core `ops/undo.rs:746` (`refuse_checkout_during_operation`), `git/gitdir.rs:903` (basta che la cartella
  `rebase-merge` esista), `ops/operation.rs:1321`. Il bisect conosce già questo stato e lo esclude (`bisect.rs`,
  `goes_on_beside`); il rifiuto del checkout, nato in un altro giro del passo 5c, no.
- **Passi**: modifiche non committate; un rebase interattivo, un *Pull (Rebase)* con autostash o un *Rebase* con
  `rebase.autoStash`; *Cancel*. Git scrive l'autostash prima del resto: fermato in mezzo, lascia una cartella che non sa più
  né continuare né annullare.
- **Che cosa succede**: checkout, *Create Branch* con checkout e bisect dicono *A rebase is in progress: Continue or Abort it
  first*; i tre pulsanti falliscono sempre, con *could not read '.git/rebase-merge/head-name'*. Il pannello dice *All
  conflicts resolved. Continue Rebase to finish*. Le modifiche dell'utente non sono né nei file né fra gli stash, e nessun messaggio dice dove.
- **Che cosa si perde**: niente è cancellato. Se ne esce solo da un terminale: `git rebase --quit`, che mette le
  modifiche fra gli stash.
- **Quanto è facile** (modifiche in corso, istanti distribuiti sulla durata del rebase):

  | Caso | Vicolo cieco |
  | :--- | ---: |
  | *Cancel*, Linux, 30.000 file | 16 su 60 |
  | CtrlGit chiuso durante il rebase, Linux, 30.000 file | 25 su 60 |
  | CtrlGit chiuso, repository minuscolo | 16 su 60 |
  | *Cancel*, repository minuscolo | 1 su 260 |
  | *Cancel* o chiusura, Windows, 5.000 file | 0 su 50 |
  | *Cancel* durante un hook `pre-rebase` lento, git 2.39.5, 2.45.4 e 2.56 | sempre |
  | Un hook `pre-rebase` che rifiuta, git 2.39.5 e 2.45.4 (non 2.56) | sempre |

  La chiusura è un processo di prova che termina, non la finestra vera. Succede anche senza modifiche in corso, più di rado: 4
  su 200 con *Cancel* in un repository minuscolo.
- **Nuovo?** Il blocco dei checkout sì. Nella 0.34.1 i pulsanti fallivano uguale e le modifiche erano nascoste uguale
  (CANCEL-1, fase 2 del [piano per radici](PIANO_PER_RADICI.md)), ma si poteva cambiare ramo.
- **Verifica**: trovato da due lettori indipendenti (b e d); contro-revisione x, dalla finestra e nel core; visto nella finestra
  vera di Windows con lo stato preparato (`win-rebase-a-meta-abort-fallito`).
- **Correzione, S, provata**: quando alla cartella mancano i file che git legge per primi, *Abort* esegue `git rebase --quit`
  e dice che le modifiche sono nello stash. Circa 45 righe nel core: vicoli ciechi 0 su 80, 159 test esistenti passati. Il
  rifiuto del checkout resta, perché la sua frase diventa vera; toglierlo soltanto lascerebbe *Abort* rotto e le modifiche nascoste.
  *Da guardare*: un rebase di un terminale ancora nel suo hook perderebbe l'autostash a favore degli stash. Rimettere le
  modifiche nei file da sole è **M**, e resta alla fase 2.

## Importanti

### I1. *Pull* dice *failed* o *cancelled* quando il ramo si è già mosso

- **Dove**: core `ops/remote.rs:908-924`, `ops/submodule_fetch.rs:163`. Il passo 5 scarica i sottomoduli dopo il merge, e il
  loro errore diventa quello del pull.
- **Passi**: un collega ha inviato il progetto ma non il commit del sottomodulo; oppure il remoto del sottomodulo non
  risponde; *Pull*, in ogni modo. Oppure *Cancel* mentre scarica i sottomoduli.
- **Che cosa succede**: *Pull failed: … Errors during submodule fetch*, ma il ramo è avanzato e i file sono cambiati. Un secondo
  *Pull* dice *completed*. Con git e con la 0.34.1 il ramo sta fermo. In un repository fidato va come git.
- **Che cosa si perde**: niente; il messaggio dice il contrario di ciò che è successo.
- **Correzione, S, provata**: *Pulled. The submodules were not fetched: …*, anche per *Cancel*. Da curare anche
  `push_refusal::pull_into` e *Pull From*. Scaricarli prima del merge, come git, è **M**.

### I2. Un clone annidato che non c'entra cambia in silenzio l'esito di un merge

- **Passi**: in una cartella del repository, anche ignorata, c'è un clone con un hook suo (`pre-commit`, husky). Un ramo rinomina
  una cartella, l'altro vi aggiunge un file; *Merge*, *Rebase*, *Cherry-Pick* o *Pull*. Impostazioni di fabbrica di git.
- **Che cosa succede**: git e la 0.34.1 si fermano con un conflitto e propongono la cartella nuova; la 0.35 unisce senza dire
  niente e lascia il file nella cartella vecchia. Con `submodule.recurse` acceso, un checkout dice *Checked out* e lascia il
  sottomodulo al commit di prima: uno *Stage all* lo registrerebbe indietro.
- **Chi lo incontra**: progetti con `tools/` o `vendor/` clonati a parte. Per il merge non ha modo di accorgersene. Un
  repository fidato va bene, ma niente lo suggerisce. La scheda lo dice; guida e changelog no.
- **Correzione**: quella piccola provata qui non ha retto alla sua contro-revisione. Rinviata (roadmap, 23), e detto nella guida e nei
  *Known issues*.

### I3. La domanda di *Abort* riscrive un file cancellato, poi *Abort* rifiuta per quel file

- **Dove**: core `ops/leaving.rs`, `made_by_a_patch` (`git apply --3way --cached`).
- **Passi**: una patch (`git am`) ferma perché i due lati aggiungono lo stesso file; si risolve cancellandolo, con la cancellazione in stage;
  *Abort Patch*. Con git 2.39.5, il minimo sostenuto, anche cherry-pick, revert e rebase; mai il merge.
- **Che cosa succede**: aprire la domanda riscrive il file; il clic rifiuta perché quel file c'è: *Move it away, then try again*.
  Spostarlo non serve, la domanda dopo lo riscrive. Nella 0.34.1 *Abort* riesce in tutti i 20 casi provati.
- **Che cosa si perde**: niente. **Via d'uscita**: mettere in stage il file ricomparso, poi *Abort*; il messaggio non lo dice.
- **Correzione, S, provata**: quella lettura in una cartella temporanea. 20 casi su 20 e 112 test passati. Da provare su Windows.

### I4. Una lettura nuova dei worktree va resa prudente come le altre

- **Dove**: core. Nell'uso normale non cambia niente, né prima né dopo.
- **Nuovo**: sì; la 0.34.1 non fa quella lettura.
- **Correzione, S, provata** con sette versioni di git: non aggiunge rifiuti.

### I5. *Prune Worktrees* rifiuta e manda in una cartella dove git non funziona

- **Dove**: core `ops/worktree.rs:295`, `:471`, `:508`.
- **Passi**: un worktree con sottomoduli, in uno un commit che nessun ramo remoto ha; la cartella del worktree cancellata dal
  gestore dei file; *Prune Worktrees*.
- **Che cosa succede**: il rifiuto è giusto (la 0.34.1 cancellava quel commit in silenzio), ma dice *Push them from there*, e in quella cartella
  ogni comando git fallisce. Nell'app non c'è altro. Il rifiuto ferma anche la pulizia degli altri worktree spariti, che
  tengono occupati i loro rami. Basta un ramo già unito con uno squash e cancellato sul server.
- **Via d'uscita**, provata, solo da terminale, in quella cartella: `git --work-tree=. push origin HEAD:refs/heads/<nome>`.
- **Verifica**: lettore b e, da solo, l'agente h nella finestra vera; contro-revisione y.
- **Correzione, S**: il comando giusto nel messaggio quando la cartella non c'è, e la pulizia degli altri, nominando i
  saltati (questa parte non è provata).

### I6. *Known issues* consiglia proprio il gesto che perde il messaggio di commit

- **Dove**: `CHANGELOG.md:141-142`: *Close the window instead: that asks*, anche per *a message being written*.
- **Che cosa succede**: chiudere la finestra o la scheda con del testo nel box del commit non chiede niente, e il testo non
  torna. Chiede solo per il messaggio di un merge modificato. Il difetto è noto (SETTINGS-1 e UIRACE-4, fase 7) e uguale
  nella 0.34.1; la frase è nuova.
- **Correzione, S**: *the edited message of a merge*, e una riga a parte: il messaggio di commit in scrittura si perde
  chiudendo la scheda o CtrlGit, su ogni sistema.

### I7. «A merge Git refuses never costs a file» è falso con `submodule.recurse`

- **Dove**: `docs/USER_GUIDE.md:198`, `CHANGELOG.md:83`, `docs/spec/features/merge.md:44`.
- **Che cosa succede**: con quell'impostazione un merge rifiutato, e *Abort*, cancellano le modifiche non committate nei
  sottomoduli; *Abort* non le nomina. È SOTTOMODULI2-1, noto, uguale nella 0.34.1. Il «never» è nuovo.
- **Correzione, S**: *costs no file of this repository*, e una riga nei *Known issues*.

### I8. Due frasi sulla fiducia vanno precisate

- **Dove**: *Security* del changelog, la guida e la scheda `repo.trust`. La 0.35 non è mai peggio della 0.34.1.
- **Correzione, S, provata**: poche righe di codice e due testi.

### I9. *Push* e *Push To…* cliccati durante un cambio di ramo pubblicano l'altro ramo

Segnalato dalla regia il 25/12/2026, dopo il primo giro, da un test rosso della CI di `b3f626f5` su Windows (run 51689502176).

- **Dove**: finestra `app.rs:4605` (`run_git_action_async_in`), `app/submodule_push.rs:333` (`start_push` non dice per quale ramo),
  `app/hooks.rs:551` (`start_pull`), `app/prompt_modal.rs:5141` (*Push To…*).
- **Passi**: doppio clic su un altro ramo; mentre il checkout dura, o aspetta un fetch in sottofondo, clic su *Push ↑1*. La finestra
  mostra ancora il ramo di prima e il pulsante è acceso.
- **Che cosa succede**: il push aspetta il checkout e poi pubblica il ramo **appena estratto**, con i commit che nessuno voleva
  inviare; la barra dice *Push completed* e il ramo del clic resta da inviare. Non serve fortuna: succede ogni volta. Lo stesso con *Undo*
  di un checkout, dalla palette, e dopo un `git switch` nel terminale se la finestra non ha ancora riletto.
  - ***Push To…*** è il caso peggiore: la finestra dice *Push 'main' to* e invia `feature` **su `origin/main`**, se il ramo è cambiato
    a dialogo aperto.
  - *Pull* unisce nel ramo sbagliato, anche quando è cliccato **prima** del checkout: la domanda dell'autostash legge su un thread, e il
    checkout entra in coda per primo.
- **L'ordine della CI** (*Push* e poi il checkout) è un'altra cosa: sbaglia solo se i due partono nello stesso istante, come nel test.
  Con 150 ms in mezzo, il tempo di una mano, è giusto 12 volte su 12 (Linux). Ritardando il thread del push il test fallisce sempre, alla
  stessa riga della CI (3627).
- **Che cosa si perde**: niente qui. Ma ciò che è pubblicato si toglie solo con un force push, e chi l'ha già scaricato lo tiene.
- **Chi lo incontra**: poco probabile per gesto; di più su un repository grande, dove il checkout dura secondi.
- **Nuovo?** No: stessi test, stessi esiti nella 0.34.1. La 0.35 ha legato al ramo *Commit and Push* (UIRACE-1), non *Push*.
  Per la regola della revisione sarebbe bloccante; lo metto importante perché c'era già e la barra dice *Checking out…*.
- **Verifica**: test per i due ordini; finestra vera di Windows, senza hook, con un ramo di 8.000 file
  (`win-push-durante-checkout-clic`, `win-push-durante-checkout-dopo`); contro-revisione u.
- **Le due correzioni**, provate da sole e insieme (suite della finestra: 1.700 passati, 0 falliti in tutti e due i casi):

  | | Legare l'azione al ramo mostrato al clic | Dare il turno nell'ordine dei clic |
  | :--- | :--- | :--- |
  | Checkout, poi *Push* o *Pull* | rifiutato, con il motivo | **pubblica ancora l'altro ramo** |
  | *Push*, poi checkout nello stesso istante | mai l'altro ramo; se perde la corsa rifiuta un push buono | giusto |
  | *Pull*, poi subito il checkout | rifiutato | sbaglia ancora |
  | *Push To…* | una riga in più, provata | non cambia |
  | Taglia e rischio | **S**; un rifiuto in più subito dopo *Create Branch* o una rinomina, un secondo clic basta | **S–M**; tocca il lucchetto di ogni scrittura; nessun blocco trovato |

- **Proposta**: nella 0.35 la prima, per *Push*, *Push To…*, *Pull* e il *Merge* della barra laterale. La seconda con la fase 13 del
  [piano per radici](PIANO_PER_RADICI.md) (UIRACE-9): da sola non basta e a ridosso della release rischia di più.
- **Il test della CI** aspetta che `git push` sia davvero partito (il suo hook `pre-push` lascia un segno), non solo il suo thread: passa
  anche con il ritardo, 10 volte su 10, e fallisce ancora se si toglie il controllo che prova. Non copre più per caso
  l'ordine sfortunato: servono i test nuovi per checkout poi *Push*, checkout poi *Pull*, *Pull* poi checkout, *Push To…* e i due insieme.

Le altre azioni che agiscono sul ramo estratto senza averlo fissato al clic:

| Azione | Legata al ramo? | Che cosa va storto |
| :--- | :--- | :--- |
| *Force Push…*, *Replace*, *Integrate*, *Pull* di *Push Rejected*, *Drop*, rebase interattivo, *Commit and Push* (il push) | sì | – |
| *Push Tag*, il ramo trascinato su un remoto, *Publish and Create* | nominano ciò che inviano | – |
| Commit | no | va sull'altro ramo |
| *Amend* | no | **riscrive l'ultimo commit dell'altro ramo** con il messaggio di questo (famiglia di UIRACE-3) |
| Commit di fixup e di squash | no | un `fixup!` per un commit che quel ramo non ha |
| *Merge*, *Rebase onto*, reset, fast-forward da un menu | no | UIRACE-2 e UIRACE-10, note |
| *Pull From…*, cherry-pick, revert, *Undo* e *Redo* | no (letto) | agiscono sull'altro ramo |
| Stash, stage, fetch, sottomoduli, LFS, impostazioni | non riguarda il ramo | – |

*Sync* non esiste nell'app.

## Contro-revisione

| Punto | Lettore | Contro-revisione | Esito |
| :--- | :--- | :--- | :--- |
| B1 | b bloccante, d importante | x: confermato, **più largo**: basta un *Cancel* | bloccante |
| I1 | a, importante | v: confermato, più comune di così | importante |
| I2 | a, importante | v: confermato, **più largo**: impostazioni di fabbrica | importante |
| I3 | c, importante | w: confermato, un po' più largo | importante |
| I4 | a | v: confermato, ristretto | importante |
| I5 | b e h, importante | y: confermato, più largo | importante |
| I6, I7 | f, importanti | w: confermati | importanti, testo |
| I8 | a e f, importanti | v: confermati | importante, testo |
| I9 | la regia, dalla CI | u: confermato, **più largo**: *Push To…*, *Pull* | importante |
| Minore 7 (clone *shallow*) | b, importante | y: confermato; c'è una via nell'app | minore |
| Minore 9 (marcatore dimenticato) | d, importante | x: ristretto, si vede prima di salvare; c'era già | minore |
| Minore 13 (`.gitignore` cambiato) | c, minore | w: ristretto; non succede cancellando solo il `.gitignore` | minore |

Gli altri minori non sono stati contro-revisionati. Due sospetti sono caduti: un checkout che «non fa e non dice niente»,
visto una volta da g e da h, succede uguale con la 0.34.1 e solo nei primi 3 secondi dall'avvio, a comandi mandati da uno
script; e uno sparse checkout non rifiutato su Windows sopra un repository annidato: git lascia quella cartella, il repository
resta (provato con quattro git e su Windows).

## Minori

Da correggere con la release, perché costano una riga o una frase:

1. **Un *Pull (Rebase)* con `submodule.recurse` rifiuta un commit locale che toglie un sottomodulo**; git e la 0.34.1 lo fanno. Nuovo.
   E il consiglio *or push them first* lì non può riuscire. Core `ops/pull_steps.rs:213`. **S**, provata.
2. **Il changelog e la guida dicono rifiutato il *Cherry-Pick* di più commit con lo stage pieno**: è vero solo se fra loro c'è un
   merge. La scheda è giusta. `CHANGELOG.md:73`, `USER_GUIDE.md:529`.
3. **Il changelog dà due durate di *Cancel***: due secondi *(a hook…)* alla riga 118, dieci alla 80. Per un hook sono 10–12 s.
   Indietro anche `ARCHITECTURE.md:1023`, `platform.md:71` e `:98`, la skill `git-semantics`.
4. **Nello sparse checkout il changelog nomina una sola eccezione**: anche merge, pull, rebase, cherry-pick e stash scrivono ancora
   sopra un file non aggiunto (FUZZFILES-1, noto; la guida lo dice).
5. **Il merge rifiutato per un file *Assume Unchanged* dice *Commit or stash***, ma prima va tolto il segno. Core
   `ops/refused_merge.rs:180`. Nuovo.
6. **La scheda `conflict.md:82-85`** promette per un file con un conflitto ancora aperto ciò che vale solo per uno risolto;
   e una riga di `changes.discard-all` non è vera quando il `.gitignore` torna indietro.

Dopo la 0.35, con il loro *Fatto quando* in roadmap:

7. ***Remove Worktree* rifiuta commit già inviati** se il sottomodulo è un clone *shallow* di un solo ramo, dicendo il falso. Nuovo.
8. ***Abort* con lo sparse checkout** rifiuta per un file tolto dall'indice e rimasto su disco, che git lascerebbe. Nuovo.
9. **Un `<<<<<<<` dimenticato accanto a un conflitto ancora intero**: scegliendo un lato, il testo scritto a mano sparisce
   dall'*Output*. C'era già.
10. **La domanda di *Abort* dice dell'utente un file unito da git** (rinominato da un lato, modificato dall'altro). Nuovo.
11. **Un file in stage non nominato da *Abort*** se il merge è stato fatto da terminale con `-X ours`. C'era già (letto).
12. ***Cancel* aspetta 10 s un hook che avvia programmi in sottofondo** dalla shell; un secondo *Cancel* non fa niente. Nuovo.
13. ***Discard all* a Cestino spento** cancella i file che un `.gitignore` cambiato non ignora più. La domanda li conta senza
    nominarli. Nuovo; il Cestino è acceso di fabbrica.
14. ***Resolve Conflicts (1)* non apre il merge tool** dopo un clic su *Graph* o dalla vista *Bisect*. C'era già, ma ora la 0.35 manda lì
    chi vuole finire il bisect. Via d'uscita: *Graph*, poi il file nel pannello.
15. ***Remove Worktree* senza *--force* con dei sottomoduli** riporta solo le parole di git, senza dire di spuntarlo. C'era già.
16. **Un file di esclusioni «tutto tranne»** (`info/exclude` o globale) nasconde ogni file nuovo. C'era già.
17. **Diff vuoto con lo *sparse index*** per un file fuori dalle cartelle scelte. C'era già.
18. **File `binary` solo secondo un `.gitattributes` non committato**: il diff in stage è diverso da git. C'era già.
19. **Un clone senza alberi (`--filter=tree:0`) con un clone annidato**: tutto rifiutato, chiamando *submodule* ciò che non lo è. Nuovo.
20. **Documenti e test**: righe **Differs** mancanti in cinque schede, i tempi del Cestino senza riga QA, *Trust This Repository?* a repository
    aperto senza test della finestra.

Viste ma non approfondite: i rifiuti nella barra di stato sono tagliati prima della via d'uscita (il testo intero è al
passaggio del mouse); un ramo creato durante un rebase sul commit d'arrivo cambia la frase *Rebasing … onto*; la ricerca dei
repository annidati all'apertura non guarda *Cancel*, e su un disco di rete che non risponde potrebbe fermare i comandi
(solo letto).

## Che cosa regge

- **Confronti a caso con git**: 4.371 operazioni su 343 storie con sottomoduli, worktree e annidati, e nessun lavoro perso da
  CtrlGit e tenuto da git; *Fetch* e *Pull*, 258 casi con quattro git, una differenza innocua; lo stato in process su
  5.350 alberi, uguale a git tranne il minore 16 e due casi in cui sbaglia git.
- **Lo scarto**: 2.690 casi per versione. Le differenze sono la correzione voluta, il minore 13 e qualche cartella vuota.
- ***Abort* e *Skip***: 1.033 fermate a caso. Ogni rifiuto è anche di git e ogni file perso è nominato, tranne I3 e i minori 8, 10 e 11.
- **Il merge tool**: 2.700 gesti a caso con scelte non salvate, mai perse in silenzio e mai bloccati; 82 comandi della palette
  provati, le perde solo *Stage All* (CONFLICT-4, noto).
- **I rifiuti nuovi** nei flussi comuni: con sottomoduli, worktree, LFS, sparse, hook, rebase e bisect, a parte i punti qui sopra,
  ognuno è vero e la sua via d'uscita funziona nell'app. Nessuna domanda di fiducia di troppo in 12 situazioni ordinarie.
- **Le dipendenze**: 15.000 diagrammi deformati senza un blocco; 4.444 file veri colorati, tempo pari; nessun lock lasciato da
  *Cancel* in 19 casi; watcher senza giri a vuoto.
- **I testi**: ogni altra frase di *Unreleased* provata è vera; `check.sh` pulito; nessuna ricetta, nessun nome di altri client.

## Percorsi nella finestra vera

Build di debug di `5fee2de3`, impostazioni e repository usa e getta. Schermate in
[`REVISIONE_MIRATA_0.35_schermate/`](REVISIONE_MIRATA_0.35_schermate/); le altre e le tracce git fuori dal repository.

| N | Che cosa | Esito |
| :--- | :--- | :--- |
| L1 | Bisect con un cherry-pick fermo: voci spente con il motivo, *Continue* o *Abort*, fine del bisect | regge, il ramo è dov'era; minore 14 |
| L2 | Merge tool con scelte non salvate: *Graph*, commit, `Ctrl+P`, *Drop Stash*, *Delete Tag* | regge |
| L3 | File risolto altrove con un marcatore rimasto | regge |
| L4 | Strumento di merge esterno che salva e che non salva | regge |
| L5 | *Abort Merge* con lavoro in stage: elenco, Cestino, ripristino; *Skip* di un rebase | regge |
| L6 | *Abort* senza niente da perdere | regge: domanda semplice |
| L7 | Rebase fermo: doppio clic, menu, palette, *Create Branch*, fine da terminale | regge |
| L8 | Scarto con un `.gitignore` nuovo: tutto, un file, una cartella, Cestino acceso e spento | regge: i file ignorati restano |
| L9 | *Stage hunk* su un file Latin-1 | regge |
| L10 | *Revert* e *Cherry-Pick* di più commit con lo stage pieno | regge; minore 2 |
| L11 | Una giornata con tre sottomoduli: apertura, fetch, pull, *Update all*, rami, push | regge: nessuna domanda di troppo |
| L12 | *Remove Worktree* e *Prune* con sottomoduli | **I5**, minore 15; con la cartella presente regge |
| L13 | *Sparse Checkout*: accendere, cambiare, repository annidato, spegnere | regge |
| L14 | Sparse: file non aggiunto, ramo locale indietro | regge: il file resta |
| L15 | Merge con *Assume Unchanged* e con lo stage pieno | regge; minore 5 |
| L16 | Un file dove c'è un sottomodulo: checkout, merge, rebase, pull | regge: *Deinitialize* sblocca |
| L17 | *Undo* e *Redo*, anche con il ramo cancellato | regge |
| L18 | *Commit and Push* con un hook lento, *Cancel*, hook che fallisce | regge: modifiche rimesse |
| L19 | Git LFS e fine riga | regge |
| L20 | Diagrammi e colori contro la 0.34.1 | regge |
| L21 | `index.lock` rimasto, anche in un sottomodulo | regge |
| L22 | Cloni annidati, uno in una cartella ignorata | regge: mai toccati |
| W1 | Windows: apertura e lista delle modifiche | regge |
| W2 | Windows: *Abort Merge* con lavoro in stage | regge: i due file sono nel Cestino vero (`win-abort-lavoro-in-stage`) |
| W3 | Windows: scelte non salvate e clic su *Graph*, poi `Ctrl+S` | regge (`win-scelte-non-salvate-graph`) |
| W4 | Windows: rebase fermo, *Check Out Branch* spento con il motivo | regge |
| W5 | Windows: bisect con un cherry-pick fermo | regge |
| W6 | Windows: *Discard all* con un `.gitignore` nuovo | regge: `.env` e gli altri restano |
| W7 | Windows: finestra *Sparse Checkout* | regge: l'avviso c'è |
| W8 | Windows: sparse checkout sopra un repository annidato | regge: il repository resta |
| W9 | Windows: rebase a metà, *Abort* | **B1** (`win-rebase-a-meta-abort-fallito`) |
| W10 | Windows: *Push* durante un checkout | **I9** (`win-push-durante-checkout-dopo`) |

## Prestazioni contro la 0.34.1

Funzioni del core in release, mediane di due giri alternati per versione (9 prove a giro su Linux, 7 su Windows), con lo stesso
file di misura nei due rami. 50.000 file in 5.000 cartelle.

| | Linux, ms | | Windows, ms | |
| :--- | :--- | ---: | :--- | ---: |
| Refresh, lettura intera | 91 → 92 | +1 % | 706 → 724 | +3 % |
| Stage di un file | 28,6 → 28,4 | −1 % | 97 → 98 | +1 % |
| Commit | 40 → 41 | +1 % | 165 → 166 | +1 % |
| Checkout | 62 → 63 | +1 % | 447 → 445 | −1 % |
| Merge | 150 → 160 | +7 % | 2.178 → 2.239 | +3 % |
| Merge con un file modificato | 211 → 223 | +6 % | 994 → 1.062 | +7 % |
| Pull con merge | 191 → 200 | +5 % | 2.451 → 2.499 | +2 % |
| Rebase, cherry-pick, revert | ±1 % | | ±2 % | |
| *Discard all*, 2.000 cambiati e 400 nuovi | 515 → 457 | −11 % | 5.605 → 5.170 | −8 % |
| *Abort* di un merge | 36 → 63 | +76 % | 149 → 514 | +245 % |

- Con 20 sottomoduli e 3.000 file: tutto entro il 5 %, tranne *Pull* su Windows (619 → 709 ms, +15 %) e *Abort* (13 → 21 ms su
  Linux, 107 → 453 ms su Windows).
- *Abort* costa di più perché ora guarda che cosa va via: voluto, e senza la domanda, che su Windows aggiunge circa mezzo secondo.
- **Processi git**: uguali per refresh, stage, commit, push, checkout, merge, fetch, rebase, stash e scarto. Di più: *Abort* 1 → 11,
  un passo di bisect con sottomoduli 1 → 2, più commit in revert 5 → 6, *Remove Worktree* con 20 sottomoduli 1 → 21.

## Non controllato

- **macOS**: niente, solo i test della CI.
- **Windows**: B1 solo contato (0 su 50) e visto con lo stato preparato; I1–I5 non provati lì; un Cestino pieno.
- **Servizi veri**: `gh`, `glab`, `az`, Gerrit; `gpg` e ssh con una passphrase; server LFS.
- **Hook di strumenti veri** (pre-commit, lefthook, lint-staged): solo dedotto; provati hook scritti a mano e quelli di forma husky.
- **B1 con la finestra vera chiusa durante un rebase**: simulato con un processo che termina.
- **Le correzioni provate** non hanno avuto clippy, né la suite completa, né Windows.

## Prove

Sul nodo Linux, fuori dal repository: `~/.cache/ctrlgit-review/rr-0350/` (brief, script, misure, finestra di Windows) e
`rr-0350-<lettera>/` (rapporto, test esplorativi, correzioni provate come diff).
