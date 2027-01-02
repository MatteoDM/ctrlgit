# Studio della fase 6: *Remove Worktree* e i commit che restano senza nome

Del 01/01/2027, su `029d60ef` (la 0.37.0). Fase 6 del [piano per radici](PIANO_PER_RADICI.md), radice R5 «si distrugge senza
inventario». Le schede dei difetti sono in [`CACCIA_PERDITE_DATI_0.35.md`](CACCIA_PERDITE_DATI_0.35.md).

## Che cosa c'è ancora

Le prove della caccia rifatte sul codice di oggi: nessuno dei 21 difetti è chiuso dalle fasi 1–5 e 11. DOMANDE-7, DOMANDE-8 e WORKTREE-7
sono nel testo e nel menu, e si vedono leggendo. CHECKOUT-8, OPERATION-7 e PICKAPPLY-8 sono lo stesso difetto in due punti (checkout e bisect).

Due forme sole:

1. **Una domanda che non legge**: *Remove Worktree*, *Prune Worktrees*, *Also delete its clone*, *Delete Tag*, *Remove Remote*.
2. **Un'azione che lascia commit senza nome e non lo dice**: checkout, bisect, *Update Submodule*, *Delete Branch*, *Clean Up
   Branches*, pull con rebase.

## Il meccanismo più piccolo

- **`ops/left_behind.rs`**, i commit che nessun nome tiene più. Tre fonti, in quest'ordine: l'avviso che git scrive già a ogni checkout
  (nessun processo in più); il reflog di `HEAD`, letto dal file, che dice quali commit sono **fatti qui** e da quali un checkout se n'è
  andato; solo se ce ne sono, un `git log … --not` su tutti i riferimenti. Un commit di altri, portato da un fetch, non è nominato; uno
  rifatto con *amend* nemmeno.
- **Il conto della fase 1** (`commits_made_at_the_stops`) si riusa per il worktree con un rebase fermo: lì `HEAD` ha anche le copie fatte da
  git, che non sono lavoro dell'utente.
- **`ops/worktree_loss.rs`**, l'inventario di un worktree: la lettura di *Delete Submodule* (file cambiati, nuovi, ignorati, marcati,
  repository annidati), più i commit, l'operazione ferma e i sottomoduli. Una parte non letta è una riga dell'inventario, mai un vuoto.
- **Chi toglie fa ciò che la domanda ha mostrato, o niente**, come gli scarti: l'azione rilegge, e rifiuta se c'è qualcosa che la domanda
  non nominava. Così i commit dei sottomoduli, che la 0.35 rifiuta sempre, si possono lasciare andare dopo averli visti.

## Dire o chiedere

git avvisa e prosegue quando un checkout lascia dei commit, e i client usati dai professionisti fanno lo stesso o tacciono. Il lavoro non è perso:
il reflog lo tiene. Quindi checkout, bisect, *Update Submodule*, *Delete Branch* e pull **dicono** nella barra quanti commit, quale è
l'ultimo e dove ritrovarli. **Chiede** solo ciò che cancella per davvero (worktree, clone di un sottomodulo), nel dialogo che c'è già;
*Prune Worktrees*, che oggi non ne ha, ne prende uno.

## Passi

1. I commit senza nome, e chi li dice: checkout, bisect, sottomoduli, pull.
2. Rami, tag, remoti, commit persi.
3. L'inventario del worktree: *Remove Worktree*, *Prune Worktrees*, la rimozione a metà.
4. Il clone di un sottomodulo.
5. Il guardiano, `tests/names_left.rs`: ogni comando che toglie un nome o sposta `HEAD` è contato, con chi dice ciò che lascia.

Taglio: la fase resta intera. Restano fuori, come da piano, il Cestino per i file ignorati (fase 9) e le versioni solo in stage (fase 10).

## Com'è andata

Fatta il 01/01/2027, nei cinque passi, tutta in una volta. Ogni difetto ha un test visto fallire togliendo la sua correzione.

**Trovato lavorando**: le strade che lasciano un commit senza nome sono più di quelle delle schede. Anche un ramo da uno stash, *Merge* trascinando un
ramo su un altro, il rebase di un ramo non estratto, una pull request aperta con il client del servizio, e un checkout con `submodule.recurse`.

**La contro-revisione**, indipendente, in tre giri (il terzo senza casi gravi: un caso importante e quattro minori, corretti). Nel primo tre casi seri, tutti nell'inventario: le modifiche messe da parte (`--autostash`) da un
rebase o da un merge fermo non erano nominate; un sottomodulo con il suo `.git` dentro la cartella era saltato; in un repository *reftable* un `HEAD` staccato
non si vedeva. Nel secondo due che venivano dalle correzioni: un commit tenuto solo dall'`HEAD` di un altro worktree passava per salvo, e l'avviso di git
su un commit dell'utente fatto in un altro worktree era taciuto. Tutti corretti, ognuno con un test. Lezione: un `HEAD` staccato non è un nome, di chiunque sia.

**Misure** (mediane di 9; repository di 20 000 file; 60 sottomoduli; worktree con 10 000 file ignorati; il numero di processi git fra parentesi):

| | Linux | Windows |
| :--- | :--- | :--- |
| Checkout fra due rami | 22 → 22 ms (2 → 2) | 277 → 277 ms (2 → 2) |
| Checkout che lascia un commit | 23 → 23 ms (2 → 2) | 278 → 277 ms (2 → 2) |
| Una risposta del bisect | 44 → 46 ms (1 → 1) | 482 → 482 ms (1 → 1) |
| Fine del bisect | 25 → 26 ms (1 → 1) | 248 → 247 ms (1 → 1) |
| *Update* di 60 sottomoduli, nessuno si muove | 149 → 150 ms (1 → 1) | 2,1 → 2,1 s (1 → 1) |
| *Update* di 60 sottomoduli, si muovono tutti | 504–536 → 507 ms (1 → 1) | 7,9 → 8,3 s (1 → 1) |
| La domanda di *Remove Worktree* | 77–82 ms (5) | 0,49 s (5) |
| La rimozione, che rilegge | 240 → 313 ms (1 → 6) | 4,6 → 5,1 s (1 → 6) |

Ogni sottomodulo estratto nel worktree aggiunge uno o due processi alla lettura del dialogo. Nel kernel Linux la domanda di *Delete Tag* trova la risposta in 0,4–2,6 s, e non fa aspettare.

## Dopo la rilettura (02/01/2027)

Una rilettura indipendente ha trovato che la fase perdeva ancora lavoro, e tre regressioni delle ultime correzioni. La causa dei casi gravi era una:
**l'inventario cercava le forme note di commit lasciati** (un checkout da un commit fatto lì), e ogni forma che non conosceva era un vuoto. Ora
parte dal contrario: **tutto ciò che il worktree è il solo a tenere** (ogni commit del reflog del suo `HEAD`, `ORIG_HEAD`, i suoi riferimenti),
e ne toglie solo ciò che l'autore ha sostituito o buttato di proposito, che conta a parte. È in `ops/head_moves.rs`.

| | Trovato | Ora |
| :-- | :--- | :--- |
| 1 | Rebase fermo di un `HEAD` staccato: i commit da cui è partito non erano nominati, né nei sottomoduli né nel *Prune* | nominati |
| 2 | Il comando «per tenerli» ne teneva uno solo | un `git branch` per ogni linea di lavoro; un `git push` che manda ogni ramo, stash e modifica messa da parte |
| 3 | *Prune* cancellava registrazioni non mostrate («duplicate entry»), anche di un worktree vivo | git dice prima che cosa toglierebbe (`--dry-run`), e ciò che non è scelto è bloccato; la chiave è la cartella Git |
| 4 | File nella cartella di un gitlink non dichiarato | nominati, e vogliono *Force* |
| 5, 6, 9, 10 | La frase del pull: muta se l'ultima punta pubblicata non era nel ramo, e per altri rami, upstream locali, *reftable*, altri refspec; una lettura per ogni riscrittura; due commit dello stesso secondo | una sola lettura della storia, e il reflog del ramo che si è tirato davvero |
| 7 | Una lettura della storia per ogni sottomodulo che si muove | solo se il commit è fatto lì |
| 8 | Annunciati i commit di altri oltre i quattro che git nomina | si guarda chi li ha fatti, tutti |
| 11 | Commit lasciati da `git rebase <onto> <ramo>` | nominati, anche se il rebase è annullato |
| 12 | Il comando di *Delete Submodule* con il sottomodulo non estratto | va dato dal suo clone, e la finestra lo dice |
| 13 | Una cartella nuova che non si può leggere | una riga della domanda, e vuole *Force* |

I quattro sospetti erano veri, e sono corretti: un `HEAD` staccato del clone principale passava per un nome; una cartella non più guardata per intero non
era richiesta; un repository fuori dall'indice era una cartella qualunque (ora è detto *a Git repository*); un cambio di `user.email` faceva tacere
l'avviso (gli indirizzi sono anche quelli del reflog).

**Il test generato** (`tests/worktree_loss_generated.rs`) fa storie a caso in un worktree (commit, *amend*, reset, checkout, rebase anche interattivi e con
`--onto`, cherry-pick, merge, `am`, bisect, stash, rami orfani o cancellati, *Undo* di CtrlGit), lo toglie e chiede a `git fsck` che cosa nessuno tiene più: niente va
via senza essere nell'inventario, e l'avviso ha il lavoro lasciato su nessun ramo, né meno né più. Ha trovato forme che nessuna lettura aveva visto: l'*Abort* di
un rebase di un altro ramo, un rebase che non ha niente da fare, una copia fatta dopo il rebase, un rebase fermo di un altro ramo.

**La contro-revisione sul codice corretto** ha trovato tre casi gravi e tre avvisi falsi, tutti corretti con un test (`tests/worktree_loss_stories.rs`): l'*Undo* di
CtrlGit scriveva nel reflog un id corto, e il commit lasciato passava per quello di un ramo; la parola «abort» nel nome di un ramo bastava a tacere; `rebase
--onto` lasciava fuori dei commit senza dirlo. Falsi: il commit di un collega da cui il worktree era stato creato, uno *squash* già unito, un ramo solo
guardato e poi rifatto altrove. Riletta la correzione, altri quattro: un rebase lasciato a metà (`--quit`), o di un commit precedente, faceva passare per
sostituito ciò a cui non era arrivato. Lezione: vale come sostituito solo ciò che il reflog dice rifatto o fuso, commit per commit, con autore e data; nel
dubbio si avvisa.

**Limiti scritti**: nel pull, un commit che il remoto ha cambiato tenendone data e titolo non è detto, né un ramo che nessun `remote.<nome>.fetch` porta
qui; nei sottomoduli le versioni sostituite con *amend* non sono contate; in un rebase senza ramo sono avvisati
lo stesso un commit tolto di proposito, uno rifatto a mano a un conflitto e uno fuso da un *fixup* che si è fermato, perché il reflog non li distingue.
Al contrario, è solo contato il lavoro fatto dopo `git switch --detach <ramo>` se quel ramo è poi rebasato da lì con un suo *fixup* e cancellato.

**Misure rifatte** (Linux): un sottomodulo grande come il kernel che si muove costa 1–2 ms da ogni punto della storia (erano 20–1 030 dopo l'ultimo giro); un
pull con rebase sul kernel dura 0,6–0,7 s con 0 come con 90 riscritture a monte (era 0,57 → 1,24 s). Le azioni di tutti i giorni sono come nella tabella sopra: checkout
23 ms, risposta del bisect 46 ms, *Update* di 60 sottomoduli 153 ms, la domanda 79 ms con 5 processi git, la rimozione 321 ms con 6. La domanda su un worktree
con 160 rebase senza ramo dura 36 ms, in un repository con 3 000 rami 67 ms.
