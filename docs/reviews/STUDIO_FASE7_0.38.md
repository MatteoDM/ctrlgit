# Studio della fase 7: i messaggi scritti non spariscono

Del 02/01/2027, su `e3248209` (dopo la fase 6). Fase 7 del [piano per radici](PIANO_PER_RADICI.md), radice R4 «testo solo nella finestra». Le schede
dei difetti sono in [`CACCIA_PERDITE_DATI_0.35.md`](CACCIA_PERDITE_DATI_0.35.md).

## Che cosa c'è ancora

Ogni difetto rifatto sul codice di oggi, con un test nuovo: 17 test, tutti falliti. Nessuno è chiuso dalle fasi 1–6 e 11.

| Difetti | Che cosa succede | Perché |
| :--- | :--- | :--- |
| SETTINGS-1, UIRACE-4 | chiudendo la scheda o CtrlGit il messaggio sparisce | nessuno lo guarda, in nessuna scheda |
| OPERATION-5, ALTRUI-4 | *Commit and Merge* rifiutato: torna il messaggio di git | la casella è svuotata prima di sapere l'esito |
| OPERATION-6 | un fetch cancella ciò che si scrive | il testo è legato ai nomi dei rami |
| SCIMMIA-4 | *Restart Conflicts* lo butta | svuotata apposta, senza dirlo |
| COMMIT-4, ALTRUI-6 | rifiuto per un sottomodulo: casella vuota | svuotata al clic, prima dei controlli |
| COMMIT-13 | la palette usa una vecchia bozza in un merge | legge l'altra casella |
| COMMIT-15 | la bozza messa via con ↑ non torna dopo un'altra scheda | al cambio si tiene il testo, non la bozza |
| TESTI-3 | l'AI o un messaggio precedente prendono il posto del testo | sostituzione diretta |
| COMMIT-11 | un messaggio oltre 64 KB svuota la cronologia | il taglio toglie anche i più vecchi |
| DOMANDE-5 | *Quit when finished* chiude su un rifiuto | guarda solo se qualcosa gira ancora |
| SETTINGS-X1 | `Ctrl+Q` chiude mentre si scrive | è la scorciatoia di egui, non quella di CtrlGit |
| DOMANDE-9 | il programma nel terminale è chiuso senza domanda | fuori dalla fase, vedi *Taglio* |

## Il meccanismo più piccolo

- **Un solo file svuota o sostituisce i due testi** (la casella del commit e il pannello di un'operazione ferma): `inspector/message_box.rs`. Prima di
  togliere un testo chiede di chi è, e se è dell'utente lo mette fra i messaggi precedenti. Sa anche che cosa **non** è suo: il modello, il messaggio
  dell'ultimo commit con *Amend*, le parole dell'AI, il messaggio preparato da git.
- **Il messaggio di un'operazione appartiene al passo**, non ai nomi dei rami: tipo, commit, numero e messaggio di git. Basta questo perché resti dopo un rifiuto, un fetch o *Restart
  Conflicts*; a un altro passo va in cronologia.
- **La cronologia c'è già**, con il suo file, il suo lucchetto e l'unione fra due CtrlGit: non si aggiunge un formato. Si aggiunge solo sapere se l'ultima scrittura è riuscita.

## L'uscita

- Il file si scrive sul suo thread; l'uscita aspetta che abbia finito (di solito pochi millisecondi, al massimo 4 secondi), e solo se c'è un testo non ancora salvato.
- **Non si può scrivere**: si dice una volta nella barra; all'uscita si riprova, e se non va si chiede, con il motivo. *Quit anyway* chiude.
- **Due CtrlGit insieme**: l'unione che c'era tiene i messaggi di tutti e due. Se l'altro tiene il file bloccato, dopo 2 secondi è come sopra.
- **Cronologia piena**: escono i più vecchi. **Il messaggio c'è già**: non si scrive niente. **Oltre 64 KB**: non ci sta, e si chiede prima di chiudere.
- Nessun disco e nessun processo git per fotogramma o per tasto.

## Taglio

DOMANDE-9 resta fuori: non è un testo di CtrlGit, vuole riconoscere che cosa gira in una shell su tre sistemi, e aggiunge una domanda all'uscita, che è una scelta di
Matteo. È in roadmap con il suo «fatto quando»; intanto la guida e le impostazioni non promettono più ciò che non c'è.

Restano fuori anche, perché già della fase 12: il push di *Commit and Push* che non parte se si lascia la scheda (COMMIT-2; ora è detto, e *Quit when finished* non
chiude) e *Amend* che resta spuntato nella scheda lasciata (COMMIT-3).

Entra invece DOMANDE-6, che era della fase 8: è la riga accanto a DOMANDE-5 (prima di chiudere si riguarda che cosa si perde).

## Com'è andata

Fatta il 02/01/2027, tutta in una volta. La finestra vera ha mostrato un difetto che i test non vedevano: la frase che dice dov'è finito il messaggio era coperta
subito da *Repository refreshed*.

**La contro-revisione**, indipendente, in cinque giri (l'ultimo senza difetti). Nel primo quattro casi seri: a una patch ferma il comando della palette perdeva l'autore (nuovo, introdotto
dalla fase); ciò che si scriveva mentre *Continue* lavorava tornava al testo di prima; *Amend* spuntato prima di un rebase; *Commit and Push* in una scheda lasciata. Nel
secondo due nelle correzioni: l'*Amend* nascosto riscriveva il commit prima della fermata, e *Clear History* buttava il testo a schermo. Nel terzo tre, tutti su *Amend*
chiesto a una fermata, e nel quarto uno ancora lì: ora appartiene al pannello, al passo, al repository e al commit per cui è stato chiesto. Ognuno ha un test. Lezione: uno stato che non si vede (una spunta in una casella
coperta) non deve decidere che cosa fa un comando.
