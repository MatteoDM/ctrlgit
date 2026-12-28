# Revisione mirata della 0.36, 28/12/2026

**Esito: a `77d21201` la 0.36 non poteva uscire.** C'erano dieci difetti da correggere prima (B1, I1–I9), il resto è minore. **Nessuna perdita di
lavoro nuova che non sia detta**, salvo il messaggio di I2 e, di rado, il consiglio di I4. Tutte le correzioni degli importanti sono piccole;
quasi tutte sono già scritte e provate. Che cosa correggere lo ha deciso Matteo: tutto nella 0.36. **Che cosa è stato corretto è nella sezione qui sotto.**

È il diff `v0.35.0..77d21201`, le cinque fasi del [piano per radici](PIANO_PER_RADICI.md) più la [ricerca corretta](STUDIO_RICERCA_0.36.md):
97 file di codice senza i test, circa 15.800 righe.

## Esito delle correzioni

Fatte il 28/12/2026 sopra `77d21201`, ognuna con i suoi test, provati anche senza la correzione.

| | Esito | Commit |
| :--- | :--- | :--- |
| **B1** | Corretto | – |
| **I1** | Corretto, più largo: ogni comando che nomina `HEAD` lo dice a git. Senza, *Undo*, *Redo*, *Hard Reset*, *Drop* e il confronto con `HEAD` erano rifiutati nello stesso repository | `234222ec` |
| **I2, I3, I4** | Corretti | `b9a99478` |
| **I5** | Corretto: Matteo ha cambiato la decisione D32 il 28/12/2026. A una fermata *Edit* di un rebase, e dove il commit è già nel ramo, *Stash* corre come *Reset* e *Amend*; a un conflitto e per ogni altra operazione ferma resta spento | `15096b02` |
| **I6** | Corretto davvero, non solo nei testi: a quei remoti CtrlGit chiede prima quali rami non ci sono più, e toglie solo quelli che quel remoto scrive. Un processo in più per loro, nessuno per gli altri | `7fae705e`, `fb09d30e` |
| **I7** | Corretto, anche per un sottomodulo dentro un altro | `dd050a52` |
| **I8** | Corretto con un'altra strada di quella proposta: un doppio clic è due clic sulla stessa cosa (ramo, tag, pull request, worktree, file) | `064c6404`, `b12f5961` |
| **I9** | Corretto: rifiutato prima, con una frase sua, anche un file tolto o rimesso a mano dopo lo stage. Lo chiede a git con la patch che userebbe | `de97fc5d`, `d03c4ded` |
| Minori b2, c2, c3 (il primo caso), d5, f7, g5, h3, a5 | Corretti | `51eebd5c` |
| e3 | La nota dei costi dice i numeri contati | `14777a47` |
| b3, b4, b5, c3 (il secondo), d3, d4, e1, e2, a6, g3, g4, g6 (una metà), h2, w1 | In [roadmap](../ROADMAP.md), *I resti della rilettura mirata della 0.36*. d3 non è entrato perché la correzione proposta riporta un errore a ogni fetch | – |
| I testi | Corretti; *Known issues* scritti; un solo blocco *Changed* | `14777a47` |
| La CI | Corretti i test, non l'app: l'immagine e il testo di un SVG sono due letture; chi conta gli aggiornamenti ora li conta senza quello periodico e senza gli avvisi dei file. Con un ritardo di 5,1 s il test di Windows cade ogni volta come nella CI | `eb2c5af0` |
| Trovato per strada | Il server finto dei test registrava la richiesta dopo aver risposto: sotto carico cadeva un test a caso | `0d8440e7` |

**La contro-revisione** (sei agenti nuovi: uno per B1, uno per I6, uno per I8, due per l'insieme, uno per I5 e le ultime correzioni) ha cambiato il risultato: ha trovato che *Prune*, con un *mirror* accanto a `origin`, avrebbe tolto i rami di
`origin`; che il doppio clic sulla riga del repository già aperto faceva ancora il checkout, e che il primo rimedio faceva lampeggiare i suggerimenti; che la correzione di d5
avrebbe lasciato sovrascrivere, in un sottomodulo, un file messo al posto di una cartella (`d03c4ded`). Sulle ultime correzioni ha trovato che, con un rebase `--root`, *Stash* era offerto anche a un conflitto di un *Reword* già risolto ma non ancora nel ramo; che un
collegamento non in stage era rifiutato troppo tardi; e che una cartella con un nome non UTF-8 non era riconosciuta. Corretti in `ee8851bf` e riletti: reggono, con un solo rifiuto di troppo, raro, in roadmap.

**Suite complete, una volta, sul codice finale**: Linux 4.334 passati, 0 falliti, 57 ignorati (con git-lfs 3.8.1 nel PATH); Windows 4.151 passati, 0 falliti, 58 ignorati.
Clippy pulito sui due nodi, e per macOS da Linux; `cargo fmt --check` e `docs/spec/check.sh` puliti.

**Nella finestra vera**: I8 su Linux (il difetto rifatto col binario di prima, 3 volte su 3; chiuso col nuovo, con i doppi clic veri che funzionano: ramo, etichetta del grafo,
subito dopo un cambio di scheda) e su Windows; I1 su Windows con una cartella `head`: *Discard All* arriva in fondo.

**Visto e lasciato**: in un repository *reftable* *Stash* salva lo stash, anche a una fermata *Edit*, ma dice che non l'ha fatto: è FORMATS-1 della
[caccia](CACCIA_PERDITE_DATI_0.35.md), che c'era già ovunque in quel formato ed è nella fase 11 del [piano per radici](PIANO_PER_RADICI.md).

**Non verificato**: la suite su macOS, che gira solo nella CI; servizi veri (`gh`, `glab`, ssh); un server LFS vero.

## Come è stata fatta

- **Un seme di build** per il commit rivisto e uno per la 0.35.0, copiati con reflink per ogni agente: «c'era già» vuol dire **eseguito sulla
  0.35.0**, salvo dove è detto *letto*.
- **Sei lettori in parallelo**: a operazioni ferme; b scarto e ripristino; c righe, patch, merge tool; d remoti, sottomoduli, LFS, impostazioni;
  e ricerca, grafo, processi git; f i testi.
- **24 percorsi nella finestra vera**: 20 su Linux (g e h, su Xvfb), 4 su Windows.
- **Tre contro-revisori** (v, w, y): ogni difetto rifatto da zero per smentirlo, sulle due versioni, prima di leggere il rapporto del lettore.
  Nessuno smentito, sei allargati, uno ristretto.
- **Le suite complete non sono state rifatte**: il codice è quello di Linux 4.277 e Windows 4.103 passati, 0 falliti. La CI di `77d21201` ha un
  test caduto per sistema ([sotto](#la-ci-di-77d21201)).

## B1

**Ciò che CtrlGit legge nella cartella Git di un repository è controllato prima di usarlo**: un valore che né git né CtrlGit scrivono lì conta come se non ci fosse. Corretto.

## Importanti

| | Che cosa | Nuovo nella 0.36 | Correzione |
| :--- | :--- | :---: | :--- |
| **I1** | *Discard All* porta i file nel Cestino e poi si ferma, se in cima al repository c'è `HEAD`; su Windows basta una cartella `head` | sì | S, provata |
| **I2** | *Continue Rebase* (o *Skip*) dopo *Cancel* butta il messaggio nuovo di un *Reword* e dice *completed* | sì | S, provata |
| **I3** | A un comando di **+ exec** fallito *Continue* chiede un messaggio che poi ignora, *Skip* è spento, e il pannello parla di conflitti | solo *Skip* | S, provata |
| **I4** | Un rebase fermato appena partito dice che le modifiche sono nello stash e di scartare i file, ma lo stash è vuoto | sì | S, provata |
| **I5** | A una fermata *Edit* *Stash* e *Continue* si rimandano a vicenda | sì, voluto (D32) | S, provata; **cambia D32** |
| **I6** | Un remoto che scarica anche tag o note tiene i rami spariti; con un nome che si scontra, fetch e pull falliscono sempre | sì | M, oppure S solo nei testi |
| **I7** | Con `submodule.recurse` un checkout, *Reset Local to Here*, *Undo* o un bisect che riporta un sottomodulo cancella le modifiche rimaste nella sua cartella | no, ma il CHANGELOG lo nega | S, provata |
| **I8** | Un doppio clic che apre un repository o un sottomodulo, o su una voce di menu, può fare il checkout del ramo che finisce sotto il puntatore | no | S, provata; da rivedere nella finestra su Windows |
| **I9** | *Stash Staged Changes Only* con un file nuovo (o rinominato) in stage e poi ritoccato: lo stash è salvato, i file restano, il messaggio fa temere una perdita | il messaggio | S |

### I testi da correggere (S)

- «A private file stays private» vale per le quattro azioni elencate, non per *Pull* con autostash, *Stash* e *Pop*, *Discard* e *Restore* di un file intero.
- «A fetch no longer deletes a tag…» non vale per *Fetch* e *Pull* con `fetch.prune` e `fetch.pruneTags` accesi insieme (D15).
- «changes only what you picked, byte for byte» non vale per i fine riga di *Discard Hunk* con `core.autocrlf=true`.
- *Delete Submodule*, *Sparse Checkout*, pulizia LFS e *Update a submodule* rifiutano, non «aspettano».
- La guida nega il caso noto di *Pull (Rebase)* in un clone *shallow*.
- Manca la sezione *Known issues*: è già scritta nel rapporto f. Due blocchi sotto *Changed* da unire.

## Minori

| | Che cosa | Nuovo | Correzione |
| :--- | :--- | :---: | :--- |
| b2 | *Hard Reset* si arrende se un file tracciato è riscritto di continuo; i file sono nel Cestino | sì | S |
| b3 | «was saved while the discard ran» di un file che nessuno ha salvato, con un `.gitattributes` nuovo | sì | S–M |
| b4 | *Discard* e *Unstage* rifiutati su due forme rare di ramo senza commit | sì | S |
| b5 | *Restore* di più file in uno sparse checkout si ferma su uno già uguale | no | S |
| c2 | Con il ramo illeggibile *Unstage Hunk* toglie il file intero dall'indice | no | S |
| c3 | Due casi rari di «changed since its changes were read» che torna a ogni clic | sì | S |
| d3 | Con `fetch.pruneTags` i tag fuori da ogni ramo non arrivano più | sì | S |
| d4 | Checkout con `submodule.recurse` e 20 sottomoduli che si spostano: da 3 a 84 processi git | sì | M |
| d5 | Con `submodule.recurse` un file solo cancellato in un sottomodulo ferma il checkout | sì | S |
| e1 | Un clic entro 200 ms dall'ultima lettera nell'imbuto lascia il posto al primo trovato | no | S |
| e2 | Due commit scelti fra i trovati si perdono al primo commit nuovo, a ricerca chiusa | no | S–M |
| e3 | In uno sparse checkout *Pull (Rebase)* passa da 5 a 16 processi git; la nota dei costi non lo dice | sì | S |
| a5, a6 | Frasi e vie d'uscita di un rebase annullato con il commit in stage, e di un cherry-pick con un commit fatto a mano | a5 | S |
| f7 | *Commit* fa un primo commit senza genitore quando il ramo è illeggibile; *Amend* e *Discard* rifiutano | no | S |
| g3 | *Continue Rebase* rifiutato cancella il messaggio appena scritto | no | S |
| g4 | *Amend Last Commit…* a una fermata *Edit* non mostra niente, e *Amend* resta acceso dopo | no | S |
| g5 | Il motivo «il repository non c'è più» si legge solo al passaggio del mouse | sì | S |
| g6 | *Pull (Merge)* fermo su un conflitto dice *failed* in rosso | no | S |
| h2 | Con l'imbuto *Reword* è offerto su un commit di un altro ramo, con una frase falsa; poi è rifiutato | no | S |
| h3 | A 1000x700 un *Find* senza risultati non mostra *Search the whole history* | sì | S |
| w1 | Con git 2.39.5 cadono due test esistenti (`refused_merges`, `reword_encodings`); cause non cercate | no | da capire |

## Che cosa regge

- **Righe e patch**: oltre 5.400 scelte nel nucleo e 1.584 clic nella finestra di prova, 0 byte sbagliati.
- **Scarto e reset**: circa 650 repository a caso confrontati con la 0.35.0 e con git; niente sparito senza Cestino.
- **Annulli**: circa 520 fermati a istanti a caso, nessuna modifica persa; 34 cloni annullati, i file dell'utente restano.
- **Uscite**: circa 1.840 azioni offerte su operazioni ferme, *Abort* riesce sempre dove git lo permette.
- **Fetch**: 250 configurazioni a caso, nessun tag, nota o ramo solo locale perso dal fetch automatico.
- **Ricerca**: un utente a caso per 85 giri; fuori da e1 la scelta non cambia mai da sola, niente resta in corso dopo `Esc`.
- **Processi git**: fuori dallo sparse checkout nessun gesto comune supera +1 rispetto alla 0.35.0. Nessun git e nessun disco sul filo della finestra.
- **La finestra**: ricerca, operazioni ferme, righe, stash, sottomoduli, sparse checkout, impostazioni, clone, una giornata comune.

## La CI di `77d21201`

Un test caduto per sistema, tre diversi, 4.276, 4.102 e 4.245 passati.

- **Linux**, `e2e_only_an_image_with_text_can_be_edited_or_blamed`: corsa del test. Guarda il testo appena arriva l'immagine, e sono due letture. Con
  un ritardo messo lì cade sempre alla stessa riga; aspettandole tutte e due passa anche col ritardo.
- **Windows**, `graph_path_filter__a_path_typed_reads_the_repository_once`, e **macOS**, `graph_filter_search__a_branch_clicked_loads_nothing_more`: tutti e due
  contano gli aggiornamenti e ne trovano uno in più. Causa trovata lavorando alle correzioni: su Windows l'aggiornamento periodico (ogni 5 s), su macOS un avviso
  tardivo dei file appena creati. L'app fa bene; corretti i test.

## Non verificato

macOS (solo la CI); un server LFS vero, `gh`, `glab`, ssh; la suite Linux locale salta quattro prove di pulizia LFS perché git-lfs non è nel PATH di
questo nodo (lanciate a parte con git-lfs 3.8.1: passano); git più vecchi solo per alcune aree; tempi su un repository enorme con antivirus.

## Dove sono le prove

Sul nodo Linux, fuori dal repository, nella cartella delle revisioni (`rr-0360*`): brief, rapporti, test esplorativi, correzioni provate come diff.
