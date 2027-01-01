# Il trascinamento dei rami: che cosa fanno i client di riferimento (0.32, fase 3)

12/12/2026. Ricerca della fase 3 del [piano della 0.32](PIANO_0_32.md), sulla voce di roadmap "Il
trascinamento dei rami: quale ramo va su quale". Tabella approvata da Matteo il 12/12/2026.

**S** è il ramo trascinato, **T** quello su cui si lascia. I nomi dei client sono i pseudonimi del
repository. Le voci di menu sono citate solo dove si vedono nella documentazione o nelle immagini del
produttore; "n.d." vuol dire che la documentazione non ne parla.

## Che cosa offrono

| Coppia | Client A | Client B | Client C | Client D | Client E | Client K |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| locale su locale | *Fast-forward master to testfill2*, *Merge testfill2 into master*, *Rebase testfill2 onto master*: fast-forward e merge cambiano T, il rebase cambia S; T non deve essere HEAD [1][3] | *Merge 'X' into master…*, *Rebase 'X' on 'master'…*, *Interactively Rebase…*: il merge cambia T, il rebase S [4][5][6][7] | niente trascinamento dei rami [9] | solo su HEAD: merge di S in HEAD, o con ⌥ il rebase di HEAD su S; cambia sempre HEAD [10][11] | su HEAD: cherry-pick, merge o rebase; su un altro ramo: *update-ref* o *reset*, che spostano S [15] | niente [18][19] |
| remoto su locale | n.d. | merge, rebase, rebase interattivo [4][7] | – | è il pull nel ramo attivo [10][13] | n.d. [15] | – |
| locale su remoto, S avanti | *Rebase main onto origin/main*, *Interactive Rebase…*, *Push main to origin/main*, *Reset main to this commit*, *Push main and start a pull request…* [2] | n.d. | – | push: "drop it onto the receiving remote branch" [12] | solo *update-ref* o *reset* di S [15] | – |
| locale su remoto, S indietro | n.d.: nessun fast-forward documentato | n.d. | – | n.d. | n.d. | – |
| remoto su remoto | rebase, push, pull request [1] | n.d. | – | n.d. | non permesso [16] | – |
| sulla riga di un remoto | n.d. (le immagini lasciano su `origin/main`) [2] | n.d. | – | "onto the remote section to publish or push it" [10] | n.d. | – |
| remoto sull'intestazione dei rami locali | n.d. | n.d. | – | pull, o con ⌥ un ramo che lo traccia [10][14] | n.d. | – |
| su un commit o un tag | *Reset X to this commit*, *Rebase X onto this commit* [1][3] | il commit si trascina solo per riordinare; spostare un ramo è una richiesta aperta [4][8] | richiesta aperta [9] | un commit su HEAD è un cherry-pick; un ramo sull'intestazione dei tag crea un tag [10][14] | *update-ref* o *reset* (S si sposta) [15][16][17] | – |
| force push dal trascinamento | il push parte subito; il force push "may" essere offerto dopo un push rifiutato; conferma n.d. [2] | n.d. | – | il force è un'opzione del dialogo di push [12] | n.d. | – |

### Fonti

Gli indirizzi non sono qui: il repository non nomina gli altri client.

1. Client A, documentazione: rami e merge, con due immagini del menu del rebase
2. Client A, documentazione: push e pull, con un'animazione del trascinamento (2025)
3. Client A, documentazione: rebase interattivo, con un'animazione
4. Client B, note di versione per i due sistemi (1.0.58: "You can drag items in both directions"; 1.0.86: merge e rebase sui rami remoti)
5. Client B, articolo del produttore sulla versione 1.48
6. Client B, segnalazione 2349 (risposta del produttore: il rebase sposta i commit del ramo trascinato)
7. Client B, segnalazione 2096
8. Client B, segnalazione 190 (aperta)
9. Client C, note di versione e segnalazione 2062
10. Client D, pagina del produttore sul trascinamento
11. Client D, documentazione: merge e rebase
12. Client D, documentazione: push
13. Client D, documentazione: pull
14. Client D, documentazione: suggerimenti sul trascinamento
15. Client E, note di versione 20.2 e 22.1
16. Client E, note di versione 25.1 e 21.1
17. Client E, documentazione: rebase
18. Client K, documentazione della cronologia e una segnalazione
19. Client H, segnalazione 3850 (aperta, del 2024)

### Che cosa se ne ricava

- **Non c'è una regola unica "cambia il bersaglio".** Client A e Client B dicono in ogni voce quale ramo
  cambia: *Merge S into T* e *Fast-forward T to S* cambiano T, *Rebase S onto T* e *Reset S to this
  commit* cambiano S. Client D e Client E fanno merge e rebase solo su HEAD.
- **Il fast-forward è documentato solo trascinando il ramo avanti su quello indietro** (Client A).
  Nessuno documenta il gesto di Matteo, il ramo indietro trascinato su quello avanti; Client A però,
  trascinando un locale su un remoto, offre *Reset main to this commit*, che sposta il ramo trascinato.
- **Un locale su un remoto è un push, un remoto su un locale un pull o un merge** (Client A, Client D).
- **Nessuno documenta una conferma a parte per il force push di un trascinamento.**

## Che cosa fa CtrlGit (deciso)

Ogni voce dice il ramo che cambia. Il ramo indietro si porta avanti in tutti e due i versi; il menu non
offre ciò che non farebbe niente (un merge o un rebase che sono lo stesso fast-forward, un push senza
niente da mandare, una pull request vuota) né ciò che git rifiuta (un push semplice di rami divergenti).

| Coppia e stato | Prima | Adesso |
| :--- | :--- | :--- |
| `main` indietro su `origin/main` | *Rebase*, *Merge* (lo stesso fast-forward), *Force Push* con la nota "Overwrite with force push?", *Pull Request* | ***Fast-forward 'main' to 'origin/main'***, *Compare* (il *Force Push* della tabella approvata è tolto dopo la contro-revisione: il lease lo rifiuta sempre, perché `main` non ha mai avuto i commit di `origin/main`) |
| locale avanti su remoto | *Rebase* e *Merge* che non fanno niente, *Push*, *Push … and set upstream* | *Push*, *… and set upstream* solo se non lo traccia già, *Interactive Rebase…*, *Compare*, *Pull Request* |
| locale su remoto, divergenti | *Push* e *Push -u* (rifiutati da git), *Force Push*, *Rebase*, *Merge* | *Merge*, *Rebase*, *Interactive Rebase…*, *Force Push (with lease)* con conferma, la nota "have diverged: merge or rebase first, or force push", *Compare*, *Pull Request* |
| remoto su locale indietro | *Fast-forward*, *Rebase* e *Merge* (lo stesso), *Push* che non manda niente | *Fast-forward*, *Compare* |
| remoto su locale avanti | *Rebase* e *Merge* che non fanno niente, nessun push | ***Push 'main' to 'origin/main'***, *… and set upstream* se non lo traccia (anche sullo stesso commit), *Interactive Rebase…*, *Compare*, *Pull Request* |
| remoto su locale, divergenti | *Merge*, *Rebase*, *Interactive Rebase…*, *Compare*, *Pull Request* | uguale |
| locale su locale, bersaglio indietro | *Fast-forward*, *Merge* (lo stesso) | *Fast-forward*, *Interactive Rebase…* |
| locale su locale, trascinato indietro | la nota "already contains" | ***Fast-forward '<trascinato>' to '<bersaglio>'***, *Interactive Rebase…* |
| locale su locale, divergenti | *Merge*, *Rebase* e *Interactive Rebase…* nei due versi | uguale |
| stesso commit | la nota, e in alcune coppie *Rebase*, *Merge*, *Compare*, *Pull Request* che non fanno niente | la nota; *Push … and set upstream* per un locale che non traccia quel remoto |
| locale sulla riga di un remoto | sempre *Push*, *Push -u*, *Force Push* | come sul ramo remoto del suo nome se c'è; altrimenti *Push* e *Push … and set upstream* (pubblicarlo) |
| remoto su remoto | *Compare*, *Pull Request* | uguali, senza la pull request quando il bersaglio contiene già il trascinato |
| remoto sull'intestazione LOCAL | *Check out 'b' (tracking 'origin/b')* | uguale |
| ramo su un commit o un tag | non esiste | in roadmap |
| storia non caricata | tutto | tutto, i due fast-forward compresi: git rifiuta ciò che non può fare |

**Q13**: *Force Push (with lease)* del menu apre **Confirm Force Push**, che dice quale ramo remoto
sostituisce; *Force with Lease* lo manda con il lease di prima (un commit che il ramo non ha mai avuto
lo ferma); il `--force` semplice del dialogo non c'è per un trascinamento.

Un ramo locale chiamato `LOCAL` o come un remoto è un ramo anche come bersaglio: il bersaglio dice se
è una sezione (l'intestazione LOCAL, la riga di un remoto) o un ramo.
