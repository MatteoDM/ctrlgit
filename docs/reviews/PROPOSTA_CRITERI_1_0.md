# Proposta: i criteri della 1.0

**Superata il 31/12/2026 come traguardo** (decisione D37): Matteo non vuole più un «1.0», ma chiudere tutte le voci aperte, una dopo l'altra; l'ordine è in
[`docs/ROADMAP.md`](../ROADMAP.md), *L'ordine del lavoro*. I criteri restano la misura della qualità, dove altri documenti li citano.

Proposta del 07/12/2026, dopo la v0.30.0; decisa con Matteo il 07 e l'08/12/2026 (le due sezioni delle
decisioni in fondo). Oggi la roadmap ha 122 voci aperte (2 di
*Alta priorità*, 31 di *Media*, 46 di *Bassa*, 29 verifiche dal vivo, 14 di test e infrastruttura) e nessun
traguardo: questa proposta dice quali di queste fermano la 1.0 e quali no, e che cosa deve essere vero il
giorno in cui si tagga.

## Che cosa vuol dire 1.0

**Si può usare CtrlGit come client git principale, ogni giorno, su Windows e su Linux, anche su repository
grandi e sotto un antivirus aziendale, senza perdere dati e senza sorprese rispetto a git.**

Da qui due conseguenze:

- La 1.0 non vuol dire "la roadmap è vuota". Le voci di *Media* e *Bassa priorità* che non toccano dati,
  prestazioni o i flussi di tutti i giorni restano per dopo.
- Conta di più che il codice sia stato usato davvero. Il progetto ha 7 settimane: il primo commit è del
  18/10/2026, e da allora ci sono 941 commit e 36 tag. La stabilità vera viene da un periodo d'uso senza
  funzionalità nuove, non da altri test.

## Criteri che fermano la 1.0

Ogni criterio ha il suo "Fatto quando". Quando sono tutti veri, la release è la 1.0.

### 1. Nessuna perdita di dati nota

Un'azione dell'app non cancella mai, senza chiedere, ciò che git non salva. Quando cancella come git e
non può fare altro, lo dice prima.

**Fatto quando:**
- in roadmap e nei *Known issues* non c'è più nessuna voce che perde dati senza una domanda;
- non c'è più nessun messaggio che dice il falso su cosa è stato perso;
- il generatore di invarianti, con molti casi (`CTRLGIT_INVARIANT_CASES` alto), tiene in `KNOWN` solo
  classi che fanno come git e lo dicono.

**Voci aperte oggi** (controllate il 07/12/2026):
- I2 e I3 della revisione del 07/12: in corso nella sessione aperta dopo la 0.30.
- **Il checkout verso un ramo dove un gitlink di `HEAD` è un file cancella il repository annidato**
  (*Bassa priorità*). Il checkout non passa dal guard e dice solo *Checked out*. È ciò che fa git, ma non
  lo dice prima.
- ***Discard all changes* con file in stage di un repository rotto** (*Media*): può dire *Nothing was
  discarded* dopo aver tolto qualcosa dall'indice.
- **Hard Reset su Windows con un file tenuto aperto** (*Media*): il Cestino si ferma a metà. Il messaggio lo
  dice, ma la cartella di lavoro resta in uno stato intermedio. Da decidere se basta dirlo.
- **Il generatore:**
  - la classe 4 (restore di una cartella con file *Skip Worktree*: git scrive gli altri file e poi
    fallisce, e il messaggio non lo dice; solo dall'API);
  - la classe 5 (il checkout con autostash scrive sopra un file ignorato, come git);
  - un repository tenuto e riassunto in "and N more", che l'invariante vuole nominato.

  La classe 3 fa come git per scelta di Matteo, e il filtro della lista dell'app non perde dati: possono
  restare.

Il checkout con autostash che **rifiuta** invece di chiedere (*Media*) non perde dati: non ferma la 1.0.

### 2. Il guard non dipende da una versione di git non provata

È la voce di *Alta priorità* "Dipendenza dalla versione di git del guard", con i suoi tre punti.

**Fatto quando:**
- i test del guard e della semantica girano con la git più vecchia supportata e con l'ultima uscita
  (2.35.8 e 2.56.0 sono già sul nodo Linux, in `~/.cache/ctrlgit-gits`);
- la versione minima di git, che il README dice già (Git 2.35+), è controllata all'avvio. Sotto il minimo
  l'app mostra un **avviso**, non un blocco: Matteo ha escluso i blocchi legati alla versione di git;
- un'estensione del repository sconosciuta aggiunge una riga alla conferma, senza rifiutare.

### 3. Prestazioni su Windows con l'antivirus acceso

È la promessa di CtrlGit. La voce di *Alta priorità* sulla lettura dello stato aspetta proprio questa misura.
Il suo "circa 2× `git status`" (188 contro 94 ms su 100 000 file) è stato misurato sul PC di sviluppo con
Defender, non con l'antivirus aziendale.

**Sul PC di lavoro una sessione non può misurare**: lì non c'è Claude (Matteo, 07/12/2026). Sul **nodo
Windows** Defender è installato ma la protezione in tempo reale è **spenta** (`RealTimeProtectionEnabled =
False`, controllato il 07/12/2026), e Matteo ha deciso di lasciarla spenta. Quindi:

- **sul nodo** si misura la base senza antivirus: processi git per azione, frame, blocchi della finestra;
- **il costo dell'antivirus** si misura solo al lavoro, con un comando *Performance Report* nell'app. Il
  comando misura sul repository aperto i quattro numeri qui sotto, e anche `git status` per confronto, poi
  li copia negli appunti. Matteo lo lancia con CtrlGit installato e incolla il testo in una sessione.
  Segue la skill `feature-completeness`: va nella palette e chiede niente da configurare.

**Fatto quando** le soglie qui sotto (approvate da Matteo l'08/12/2026) sono rispettate in due posti: sul
nodo Windows, e nel *Performance Report* del PC di lavoro, su un repository di lavoro vero.

| Su un repository di 100 000 file tracciati | Soglia |
| :--- | :--- |
| Apertura fino al grafo disegnato | ≤ 3 s |
| Rilettura dello stato dopo una modifica | ≤ 1,2 × `git status` sulla stessa macchina |
| Scorrimento del grafo e delle liste | nessun frame sopra 50 ms |
| Clic su un'azione comune (stage, discard di un file, apertura di un diff) | la finestra non si ferma più di 100 ms |

La scelta della voce di *Alta priorità* (gix o `git status` sui repository grandi) si prende con quei
numeri.

**Da misurare nella stessa sessione**, perché toccano Windows nei flussi comuni:
- *Hard Reset: ciò che resta del costo del guard* (*Media*): due `git diff` a ogni lettura;
- *Interactive Rebase 'a' onto 'b'* con centinaia di commit già in `b` (*Media*): sopra circa 790 commit la
  riga di comando supera il limite di Windows e il rebase **fallisce**;
- `index.lock` lasciato da un `git diff` fermato con *Cancel* (*Media*);
- il difftool con molti file, tutti su una riga (*Bassa*).

Il rebase che fallisce ferma la 1.0 se si riproduce con una storia realistica. Gli altri la fermano solo
se superano le soglie qui sopra.

### 4. Le prove dal vivo su Windows dei flussi di tutti i giorni

**Fatto quando** sono fatte, nella finestra vera su Windows 11 e Windows 10, queste voci della sezione 2:
- l'aggiornamento dell'installer;
- la scala dello schermo al 125% e al 150%;
- Gestione credenziali;
- il piano dei residui della ristrutturazione, cioè il Cestino vero di Windows con discard, Hard Reset e
  stash, insieme alla voce di codice *Windows: Discard con il Cestino, ciò che resta* (*Media*);
- le correzioni delle review 2026-11-25, 2026-11-26 e 2026-12-01;
- Windows 10 con l'agente SSH locale.

Il resto della sezione 2 Windows (`Shift` + rotella, `diff.guitool`, trascinamenti da Explorer con un
dialogo aperto) non ferma la 1.0.

### 5. Gli account veri dei servizi principali

**Fatto quando**, con un account reale, su GitHub (anche con organizzazioni) e su GitLab.com, questi
passi funzionano: *Test Connection*, clone dalla lista, elenco delle PR e delle MR con i filtri, checkout,
*Create Pull Request…* e stato della CI.

Come si prova:
- **GitHub**: `gh` è autenticato come `MatteoDM` sia sul nodo Linux sia sul nodo Windows, con gli scope
  `repo`, `workflow`, `read:org` e `gist`. Le prove usano un repository privato usa e getta, creato con
  l'OK di Matteo perché agisce sul suo account. CtrlGit gira con una configurazione di prova
  (`CTRLGIT_CONFIG_DIR`) e il token passa da Git Credential Manager o da `gh`.
- **GitLab.com**: l'account di Matteo è sul Chromebook, non sui nodi. Lui crea un token personale con
  scadenza breve (7 giorni) e scope `api`, su un progetto usa e getta, e lo dà alla sessione di prova. Va
  solo nella configurazione di prova e si revoca alla fine (scelto da Matteo l'08/12/2026: il token lo crea
  quando si arriva alla candidata).

Per Azure DevOps e Bitbucket (Cloud e Data Center), mai provati con un account reale, ci sono due strade:
1. provarli allo stesso modo prima della 1.0;
2. marcarli **Preview** nell'app e nel README, e provarli dopo.

Si va con la 2: Matteo non ha account su quei servizi.

### 6. Le piattaforme

La 1.0 è per **Windows e Linux**. **macOS resta fuori**, come dice già il README ("no official builds for
macOS for now"), perché non abbiamo un Mac:
- i due nodi sono Linux e Windows;
- la licenza di macOS permette di farlo girare in una macchina virtuale solo su hardware Apple;
- i runner macOS di GitHub Actions sono fermi per il billing.

Le librerie passano il clippy incrociato per macOS, ma il binario `ctrlgit` ne è fuori, perché `mimalloc`
vuole un compilatore C, e nessuno l'ha mai aperto su un Mac. macOS rientra quando c'è un Mac per le voci
della sezione 2. Le note della 1.0 lo dicono.

### 7. Un periodo d'uso senza funzionalità nuove

**Fatto quando:**
- dopo l'ultima funzionalità nuova, Matteo ha usato CtrlGit come client principale sui repository di
  lavoro per **4 settimane** (Matteo, 08/12/2026; la proposta diceva 3);
- nelle **ultime 2** non è emerso nessun bloccante o importante nuovo;
- il registro dei crash è vuoto.

In quel periodo entrano solo correzioni.

### 8. Una revisione completa sulla candidata

**Fatto quando** `/revisione-completa`, lanciata da Matteo, è girata sulla candidata alla 1.0 e ha zero
bloccanti e zero importanti aperti. Poi c'è la revisione mirata solita prima della release.

### 9. Installazione senza avvisi che spaventano

Oggi l'installer Windows non è firmato: SmartScreen lo blocca con *Windows protected your PC*. Per un
utente che non conosce il progetto, è il primo contatto.

**Niente budget per la firma** (Matteo, 07/12/2026: i certificati costano circa 100 al mese). La 1.0 esce
**senza firma**.

**Fatto quando**:
- la guida e la pagina della release dicono che cosa mostra SmartScreen e come andare avanti (*More info →
  Run anyway*);
- dicono che il file si verifica con `SHA256SUMS.txt`, che le release pubblicano già.

Due strade più economiche, da controllare dopo la 1.0:
- [SignPath Foundation](https://signpath.org/) firma gratis i progetti open source. Chiede però una build
  automatica collegata al repository, cioè GitHub Actions, che oggi è fermo per il billing.
- [Azure Artifact Signing](https://azure.microsoft.com/en-us/pricing/details/artifact-signing/) parte da
  9,99 $ al mese. Non si sa se accetta uno sviluppatore singolo in Italia: da verificare.

La voce "Firma del codice" della sezione 4 resta aperta. Copre anche l'app macOS, fuori dalla 1.0
(criterio 6).

### 10. Una documentazione da prodotto

Aggiunto il 07/12/2026 su richiesta di Matteo. Oggi la documentazione è il punto più indietro rispetto
al codice:
- **La guida per l'utente** (`docs/USER_GUIDE.md`, 962 righe) è cresciuta per aggiunte a ogni
  modifica, e si legge come un CHANGELOG:
  - 225 paragrafi superano i 400 caratteri, e il più lungo ne ha 6 700;
  - i casi limite sono spiegati più dei flussi base;
  - alcune parti sono nella sezione sbagliata: la fiducia nei repository che eseguono comandi sta sotto
    *Multi-Repository Tabs*.
- **Il README** (519 righe) mescola la presentazione con le chiavi di `config.json` e un elenco di
  funzionalità di un centinaio di righe.
- **ARCHITECTURE e DEVELOPMENT** vanno controllati contro il codice dopo la ristrutturazione: il guard,
  la coda dei lavori, `open_dialog`.
- **`docs/reviews/`** (6,8 MB, circa 21 000 righe di documenti di lavoro in italiano e 65 file di test
  esplorativi) è pubblico nel repository.

Il `CHANGELOG.md` resta il registro dettagliato: la guida non lo ripete.

**Fatto quando:**
- **La guida per l'utente è riscritta per compiti**: primi passi, il lavoro di tutti i giorni, storia e
  grafo, conflitti, remoti e PR, sicurezza (le domande prima di cancellare, il Cestino), repository
  grandi e Windows, impostazioni. Paragrafi corti; i casi limite vanno nel CHANGELOG o in una sezione
  *Dettagli* in fondo.
- **La guida contiene** i limiti noti (sezione 3 della roadmap), la nota su SmartScreen (criterio 9), i
  servizi in *Preview* (criterio 5) e le piattaforme (criterio 6).
- **Il README è corto**: cos'è CtrlGit, uno screenshot, l'installazione e i link. La configurazione passa
  nella guida.
- **ARCHITECTURE e DEVELOPMENT** sono controllati contro il codice, con una contro-revisione.
- **Un test controlla** che ogni comando della palette sia nominato nella guida, accanto ai test di
  `feature-completeness`.
- **`docs/reviews/` è in archivio** come ha deciso Matteo l'08/12/2026 (decisione 5 qui sotto): i
  documenti chiusi nel ramo `archive/reviews`, in `main` l'indice, i documenti aperti e i test
  esplorativi ancora legati a una voce aperta.

**Quando**: durante il periodo d'uso senza funzionalità nuove (criterio 7). Se la scriviamo prima, va
riscritta a ogni cambio.

## Cosa non ferma la 1.0

- Le voci di *Media* e *Bassa priorità* che non sono nominate nei criteri 1–4: casi limite di repository
  annidati, embedded o rotti, testi da stringere, *Restart* offerto troppo presto, la finestra stretta,
  *Una sola finestra*, i fork su Azure DevOps e simili.
- I *Limiti noti* della sezione 3, purché scritti nella guida per l'utente.
- La sezione 4 (test e infrastruttura), compresa la firma del codice (criterio 9). Vanno comunque risolti
  il test instabile `inproc_setting` e `chrono` non più mantenuto, se nel frattempo c'è un'alternativa.

## Percorso proposto

1. **0.30.1**: I2 e I3, in corso. La revisione diceva che potevano aspettare. Matteo ha scelto il 07/12 di
   farli subito.
2. **0.31**: la dipendenza dalla versione di git (criterio 2), la misura di base sul nodo Windows e il
   *Performance Report* da lanciare al lavoro; con quei numeri si sceglie la lettura dello stato
   (criterio 3).
3. **Candidata alla 1.0**:
   - per prima, le git di Debian 12 (2.39) e Ubuntu 24.04 (2.43): la voce di roadmap "Le git più vecchie
     della 2.45", punti che toccano quelle due versioni; il minimo provato scende a 2.39 (Matteo,
     08/12/2026; criterio 2);
   - la revisione dell'interfaccia: menu, palette e impostazioni, senza doppioni né strade senza
     uscita (voce di roadmap in *Media*, chiesta da Matteo l'08/12/2026), con le correzioni che decide;
   - prove dal vivo su Windows (criterio 4);
   - account veri su GitHub e su GitLab (il token di 7 giorni di Matteo), con Azure DevOps e Bitbucket in
     *Preview* (criterio 5);
   - la guida per SmartScreen (criterio 9);
   - da qui, niente funzionalità nuove.
4. **Periodo d'uso** di 4 settimane (criterio 7), con le sole correzioni, la documentazione e l'archivio
   di `docs/reviews/` (criterio 10) e la revisione completa (criterio 8).
5. **1.0.0**.

## Decisioni di Matteo (07/12/2026)

- **Prestazioni**: una sessione non può misurare sul PC di lavoro, dove non c'è Claude. Sul nodo Windows
  la protezione in tempo reale di Defender resta spenta. Il costo dell'antivirus passa quindi dal
  *Performance Report*, che si fa nella 0.31 (criterio 3).
- **Account veri**: GitHub dai nodi, con `gh`. Per GitLab l'account è sul Chromebook (criterio 5).
- **macOS**: nessun Mac sui nodi, quindi fuori dalla 1.0 (criterio 6).
- **Firma del codice**: niente budget, la 1.0 esce senza firma (criterio 9).

## Decisioni di Matteo (08/12/2026)

Le cinque domande rimaste aperte il 07/12, chiuse con la nuova regia dopo la 0.30.1:

1. **La definizione della 1.0** va bene così.
2. **GitLab**: Matteo crea un token personale di 7 giorni (scope `api`) su un progetto usa e getta
   quando si arriva alla candidata, non prima. Va solo nella configurazione di prova e si revoca alla
   fine. GitLab.com si prova quindi con un account vero; solo Azure DevOps e Bitbucket vanno in
   *Preview* (criterio 5).
3. **Le soglie del criterio 3** vanno bene come sono, compresa la rilettura dello stato entro 1,2 ×
   `git status`.
4. **Il periodo d'uso** è di **4 settimane**, e nelle **ultime 2** non deve emergere nessun bloccante
   o importante nuovo (criterio 7, cambiato da 3 settimane).
5. **`docs/reviews/`** va in archivio durante il periodo d'uso, con la documentazione (criterio 10):
   - i documenti chiusi vanno nel ramo `archive/reviews`, con la loro storia;
   - in `main` restano:
     - l'indice, con i link al ramo;
     - i documenti aperti (piani in corso, questa proposta, l'ultima revisione);
     - i test esplorativi ancora legati a una voce aperta, finché la voce si chiude o il test
       entra nella suite come `#[ignore]`;
   - i link della roadmap puntano al ramo.

   Matteo ha chiesto se così si perdono informazioni per le correzioni. No:
   - ogni punto non corretto di una revisione chiusa è già in roadmap con il suo *Fatto quando*;
   - il ramo si legge senza checkout (`git show archive/reviews:docs/reviews/<file>`).
