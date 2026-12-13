# La vista dei conflitti quando un'operazione si ferma (0.32, fase 5)

13/12/2026. Ricerca della fase 5 del [piano della 0.32](PIANO_0_32.md), sulle due voci di roadmap "Un
conflitto o un rebase fermo non porta alla vista dei conflitti" e "La vista dei conflitti: lo scorrimento
orizzontale del pannello *Output*". Le regole proposte sono in fondo; diventano decisioni col sì di Matteo.

I nomi dei client sono i pseudonimi del repository. "n.d." vuol dire che la fonte non ne parla. **[F]** è
detto da una fonte (guida, note di rilascio, issue); **[C]** è letto nel codice sorgente (Client K e Client F
sono open source; Client L in parte). Il comportamento di oggi è letto nel codice di `main` a `3e62043f` e
provato nella finestra vera (schermo virtuale, repository usa e getta con righe di 300 caratteri).

## Che cosa fa CtrlGit oggi (provato nella finestra)

| Caso | Che cosa si vede |
| :--- | :--- |
| Merge dal menu del ramo, un commit selezionato nel grafo | si apre da sola la vista: *Merge Conflicts* a destra, il primo file nello strumento di merge |
| Rebase dal menu del ramo, un commit selezionato | uguale: *Rebase Conflicts*, *Commit 1 of 3*, il file aperto |
| *Continue Rebase* che si ferma al commit dopo | uguale: *Commit 2 of 3*, il file aperto di nuovo |
| Rebase lento (un hook `pre-rebase` di 4 s), e intanto l'utente passa a un altro repository | nell'altro repository la barra di stato dice in rosso **"Rebase failed: Git error: Rebasing (1/3) error: could not apply …"**, come un errore e senza dire quale repository; tornando al primo, la vista si apre |
| Rebase interattivo fermo su `edit` (o `break`), senza conflitti | dal codice: la barra di stato dice "Stopped at <commit> to edit it: amend the commit (or commit more), then Continue", ma la finestra resta dov'era (`maybe_auto_open_conflict_view` guarda solo i conflitti) |
| Conflitto da terminale, visto al refresh | si apre la vista da qualunque vista (*Compare*, *Reflog*, un file), una volta per fermata (test `e2e_a_conflict_from_a_terminal_opens_the_merge_tool_from_any_view`) |

Il caso del video di Matteo (rebase di 312 commit di `gimp-3-2` su `origin/HEAD`, fermo al commit 5 su un
`.po` con 111 conflitti) non si è riprodotto nei casi qui sopra: la vista si apre in tutti quelli lanciati
dal repository sullo schermo.

## A. Un merge si ferma sui conflitti

| Client | Che cosa compare senza clic |
| :--- | :--- |
| Client K | [C] una notifica non modale "There are merge conflicts…", con *Show Changes* che apre la vista delle modifiche; i file nel gruppo *Merge Changes*; il pulsante di commit diventa *Continue*. Lo strumento di merge **non** si apre da solo [1][2][3] |
| Client F | [C] una finestra modale "Resolve conflicts before Merge" con la lista dei file, *Continue merge* e *Abort merge*; chiusa, resta un banner con *View conflicts* [8][9] |
| Client A | [F] "il pannello dei commit mostra i file in conflitto; un clic apre il Merge Tool" [11]; la guida rapida dice invece "apre il Merge Tool" [12] |
| Client B | [F] una barra di notifica quando il repository è in un merge (1.0.7) [15] |
| Client D | [F] un'icona accanto a *Working Copy*; nella vista *Working Copy* l'area di commit è sostituita dallo stato e da *Abort*; un file selezionato apre il *Conflict Wizard* [16][18] |
| Client L | [F] "il dialogo dei conflitti si apre **da solo** quando git trova un conflitto"; chiuso, un nodo *Merge Conflicts* nella finestra dei commit [19] |
| Client C | [F] i file segnati nelle modifiche, ciascuno con *Resolve* [23] |
| Client E | [F] l'operazione si ferma; il *Conflict Solver* si apre a mano [27][28] |

## B. Un rebase si ferma: conflitti, rebase interattivo, `edit`/`break`

| Client | Che cosa compare |
| :--- | :--- |
| Client K | [C] come il merge; la barra di stato dice "(Rebasing)", il messaggio del commit fermo nella casella, *Continue Rebase*. Niente rebase interattivo [1][2][3][4] |
| Client F | [C] la modale "Resolve conflicts before Rebase" [8][9]; niente passo `edit` |
| Client A | [F] "risolvi i conflitti che fermano il rebase e continua" [12]; il rebase interattivo non ha `edit` [13] |
| Client B | [F] *Continue rebase* compare a conflitti risolti (1.0.72) [15]; `edit`: n.d. |
| Client D | [F] su un passo `edit`: "si apre la vista *Working Copy* per questo commit… poi *Continue*" [17] |
| Client L | [F] a ogni fermata una notifica in basso a destra con *Continue* e *Abort*; i conflitti aprono il dialogo dei conflitti [19][20] |
| Client C | [F] *Continue rebase* e *Abort rebase* dopo aver modificato un commit [23][24] |
| Client E | [F] un banner con *Continue*, *Abort* e *Step* (al passo *Modify*, cioè `edit`) [25][26] |

## C. Cherry-pick e revert

| Client | Che cosa compare |
| :--- | :--- |
| Client K | [C] cherry-pick: notifica con *Show Changes*; niente revert [1] |
| Client F | [C] cherry-pick: la stessa modale e lo stesso banner [8] |
| Client D | [F] corretto nella 9.0: "una finestra d'errore si apriva se cherry-pick o revert finivano in conflitto" [18] |
| Client L | [F] lo stato nella barra, *Continue Cherry-Pick* nel widget [20] |
| Client A, B, E | n.d. oltre alle note di rilascio [14][15][27] |

## D. Si cambia vista? E un'altra scheda di repository?

- Client K [C]: no, solo la notifica; una finestra è un solo workspace [1].
- Client F [C]: la modale si apre sopra qualunque vista, **solo per il repository selezionato**; un altro
  repository la mostra quando lo si riapre [8].
- Client L [F]: un dialogo o una notifica sopra la vista corrente [19][20].
- Client D [F]: segna la sidebar; se cambia vista, n.d. [16].
- Gli altri: n.d.

## E. La fermata arriva da un terminale

- Client K [C]: al refresh compaiono il gruppo *Merge Changes*, "(Rebasing)" e *Continue*; nessuna
  notifica, che viene solo dai comandi lanciati dall'app [1][3].
- Client F [C]: a ogni refresh, se trova conflitti senza un'operazione nota, apre la stessa modale per il
  repository selezionato [8][10].
- Client L [F]: compare il nodo *Merge Conflicts*; che si apra il dialogo, non detto [19].
- Client A [F]: un rebase iniziato in Client A va finito lì [13]. Gli altri: n.d.

## F. Lo strumento di merge a tre parti: scorrimento orizzontale e numeri di riga

| Client | Che cosa fa |
| :--- | :--- |
| Client K | [C] `ScrollSynchronizer`: lo scorrimento orizzontale di un pannello si copia su **tutti** gli altri, il risultato compreso, in ogni disposizione [5]; aggiunto su richiesta nel 2022 ("sync horizontal scrolling similar to diff editor") [6]. Ogni pannello è un editor con i numeri di riga nel margine, che non scorre col testo [5] |
| Client L | [C] `ThreesideSyncScrollSupport`: sinistra, risultato e destra scorrono insieme anche in orizzontale [21]; numeri di riga e scorrimento sincronizzato sono impostazioni del visore [22] |
| Client E | [F] *Merge Below* porta il risultato sotto, "utile per i file con righe lunghe" [28]; sincronia n.d. |
| Client A | [F] corrente a sinistra, destinazione a destra, risultato sotto [11]; scorrimento n.d. |
| Client B, C, D | disposizione documentata [15][16][23]; scorrimento n.d. |

In breve:
- **Chi apre qualcosa da solo** lo fa per il repository sullo schermo (Client F, Client L, Client A nella
  guida rapida); nessuno porta l'utente in un altro repository. Chi non apre niente (Client K) mette in
  evidenza lo stato e il pulsante per continuare.
- **`edit`**: Client D apre la vista delle modifiche del commit, Client E dà *Continue*/*Abort*/*Step* nel
  banner.
- **Scorrimento**: i due editor a tre parti con il codice leggibile (Client K, Client L) danno a tutti e tre
  i pannelli lo stesso scorrimento orizzontale, e tengono i numeri di riga in un margine che non scorre.

## I tre difetti dello scorrimento (riprodotti nella finestra)

1. **Lo sfondo**: le fasce dell'*Output* finiscono a `ui.max_rect().right()`, che dentro un'area che
   scorre è la larghezza della vista **dall'inizio del contenuto**: scorrendo di *x* la fascia finisce *x*
   pixel prima del bordo destro (`render.rs`, `full_right`).
2. **I numeri di riga** (e in A e B la barra colorata e le spunte) stanno nel contenuto che scorre: si vede
   già con uno scorrimento di sei righe (`pane_cell`, `render_output_editor`).
3. **L'*Output* "torna a 0"**: quando A e B scorrono, l'*Output* chiedeva a egui uno scorrimento oltre la
   sua larghezza (le sue righe più corte di quelle di A e B, e la mappa `output_x_for` che spostava la
   colonna). egui disegna il contenuto con lo scorrimento chiesto e lo riporta nei limiti solo **dopo**:
   per un fotogramma il testo andava oltre, poi tornava indietro di colpo verso sinistra. È il "reset di
   posizione verso sinistra" che Matteo vede nel terzo editor (13/12/2026), non legato alla lentezza.
   Misurato con una sonda: il testo dell'*Output* a x 56, 38, 26, −7, −30, poi fuori, poi di nuovo a 81
   quando A si ferma. Ora lo scorrimento chiesto è sempre nei limiti e l'*Output* è largo abbastanza per
   seguire A e B: stessa colonna a ogni fotogramma.

## Decisioni di Matteo (13/12/2026)

- Regole 1–3 approvate come proposte qui sotto; la 4 (fermata vista al refresh): **la vista si apre**, una
  volta per fermata, chiusa resta chiusa fino alla fermata dopo.
- Il messaggio della regola 3, come scritto nel codice: *'repo2' stopped on 1 conflicted file: switch to it
  to resolve them, then continue, or abort* (per un `edit`: *Stopped at … (in repo2)*).
- Lo scorrimento: l'*Output* segue sempre A e B (regola qui sotto); i numeri di riga, le lettere, le barre e
  le spunte fermi a sinistra nei tre pannelli.

Che cosa hanno mostrato i test sul codice di prima: per una fermata su conflitti nel repository sullo
schermo la vista si apriva già subito, da qualunque vista (`open_conflict_file` porta già al grafo con la
riga WIP): i cinque test "at once" passano anche lì e restano come guardia. Cambiano davvero la fermata su
`edit`, la fermata in un altro repository e lo scorrimento. Il caso del video di Matteo resta non riprodotto
(in roadmap).

## Le regole proposte

**Per ogni operazione che si ferma** (merge, rebase, rebase interattivo, cherry-pick, revert, pull con merge
o rebase, patch, drop):

1. **Lanciata da CtrlGit nel repository sullo schermo, ferma su conflitti**: si apre la vista dei
   conflitti, da qualunque vista (grafo con un commit selezionato, *Compare*, *Reflog*, un file aperto):
   la riga WIP selezionata, il pannello dell'operazione a destra, il primo file in conflitto nello
   strumento di merge. È ciò che fa oggi; diventa la regola scritta, con un test per merge, rebase, rebase
   interattivo e cherry-pick. Un dialogo aperto resta sopra.
2. **Rebase interattivo fermo su `edit` o `break`** (nessun conflitto): la riga WIP selezionata e il
   pannello dell'operazione a destra (*Rebase in progress*, *Continue Rebase*), come fa Client D; niente
   strumento di merge, non c'è niente da risolvere. Oggi la finestra resta dov'era.
3. **Ferma in un altro repository** (l'utente è passato a un'altra scheda mentre girava): CtrlGit non
   cambia repository. La barra di stato dice "Rebase in 'repo2' stopped on 1 conflicted file: open it to
   resolve them" invece dell'errore rosso di oggi; tornando su quel repository la vista si apre (oggi già
   così).
4. **Vista al refresh** (lanciata da un terminale): come la regola 1, una volta per fermata; chiusa con
   *Esc* o ✕, resta chiusa finché l'operazione non si ferma a un altro commit. È ciò che fa oggi.

**Lo scorrimento**: in A, B e *Output* i numeri di riga, le lettere d'origine, la barra colorata e le
spunte restano fermi a sinistra e il testo scorre sotto; le fasce colorate arrivano al bordo destro a ogni
scorrimento; l'*Output* ha sempre lo stesso scorrimento orizzontale di A e B (come Client K e Client L),
anche quando le sue righe sono più corte: ha lo spazio per seguirli, così nei tre pannelli si vedono le
stesse colonne.

## G. Lo strumento a tre vie a tutta finestra (richiesta di Matteo del 13/12/2026)

Dal video di Client A (*What Is a Merge Conflict and How to Resolve It*, 2:57, fonte 30), fotogramma per
fotogramma:

| Momento | Client A | CtrlGit oggi (provato nella finestra, repository con 4 file in conflitto) |
| :--- | :--- | :--- |
| Il merge si ferma | un toast rosso *Merge Failed*, una barra arancione nel grafo, nel pannello destro *2 file conflicts in working directory* con **View conflicts**: niente si apre da solo | si apre da sola la vista (regola 1 di questa fase) |
| Il pannello dei conflitti | *Merge conflicts detected*, *Merging A into B*, **Conflicted Files (2)** con **Mark all resolved**, **Resolved Files (0)**, il messaggio di commit, **Commit and Merge**, **Abort Merge** | lo stesso, più rerere, *Restart conflicts*, *Unstaged Files* con *Stage all*, il passo (*Commit 1 of 2*), *Skip commit*, *Continue without hooks* |
| Clic su un file | **lo strumento prende tutta la finestra** sotto la toolbar: niente sidebar, niente grafo, **niente pannello destro** | lo strumento prende il centro; la sidebar si nasconde (`ctrlgit.conflicts.hideSidebar`), **il pannello destro resta** (~28 % della larghezza a 1280 px) |
| Intestazione | nome del file, *(9 conflicts)*, **Open in external merge tool**, **Save**, ✕ | *file 1 of 4* ▲▼, nome, *(2 conflicts)*, **Open in External Merge Tool**, **Save and mark resolved**, ✕; sopra resta la barra *Merge in progress* con **Abort** e **Resolve Conflicts (N)** |
| Pannelli | A e B con una spunta per lato e una per blocco, *Output* con *conflict 1 of 9* ▲▼ e **Reset** | uguale, con *Clear Selections*, *Auto-resolve with AI*, la ricerca, il righello |
| Dopo il salvataggio | torna al pannello: il file passa in *Resolved Files*, l'utente sceglie il prossimo | apre da solo il file dopo; dopo l'ultimo torna il grafo con il pannello e **Commit and Merge** attivo |
| Cancellato/modificato | niente strumento: una barra di scelte in alto, **Keep Modified Version**, **Delete The File**, **Keep Base Version**, **Cancel** | lo strumento con A pieno e B *(no lines on this side)*: spuntare B cancella il file, più **Keep base version**; nessuna parola dice "cancellato in feature" |
| Binario | (non mostrato) | *Use current version* / *Use incoming version*, che risolvono subito |

Provati nella finestra vera anche: un rebase fermo (*Commit 1 of 2*, **Skip commit**, **Continue
Rebase**, **Abort Rebase**), uno stash applicato in conflitto (B si chiama *Incoming (theirs)*, nessuna
operazione da continuare), una patch (`git am`, **Continue Patch**, **Skip this patch**). Merge, rebase,
rebase interattivo, cherry-pick e revert lanciati da CtrlGit sono nei test `stop_view.rs`.

**Difetti trovati nella simulazione:**

1. **Lo strumento mostrava un conflitto finito** (corretto in questa fase): aperto su uno stash in
   conflitto, se da terminale lo stash si annulla e una patch o un merge si ferma sullo stesso file,
   restava il contenuto dello stash, e salvarlo l'avrebbe scritto sopra. Ora il file si rilegge (test
   `conflict_resolve__a_new_stop_on_the_same_file_is_read_again`).
2. **L'intestazione si sovrappone** quando è stretta: sul file cancellato/modificato *(1 conflict)* finisce
   sopra *Open in External Merge Tool* e il nome del file diventa "…".
3. Il cancellato/modificato non dice quale lato ha cancellato il file, e cancellarlo vuol dire spuntare un
   lato vuoto.

**Si può fare a tutta finestra?** Sì, e senza vicoli ciechi, perché ogni uscita resta raggiungibile:

- la barra sopra lo strumento (*Merge in progress*, **Abort**, **Resolve Conflicts (N)**) resta: Client A
  non ce l'ha, da noi è la via d'uscita sempre visibile;
- ✕ o `Esc` chiudono lo strumento e tornano grafo, sidebar e pannello; dopo l'ultimo file salvato tornano
  da soli con **Continue …**/**Commit and Merge**;
- ▲▼ e `Alt+Su/Giù` passano fra i file; il messaggio di commit, *Skip*, *Continue*, *Mark resolved* e
  *Restart conflicts* stanno nel pannello, che serve **dopo** la risoluzione, non durante;
- come per la sidebar (`Ctrl+Shift+B`), il comando che mostra il pannello destro lo riporta "per questa
  volta" mentre lo strumento è aperto.

Il costo: il meccanismo c'è già per la sidebar (`conflict_sidebar_override`); serve lo stesso per il
pannello destro, l'impostazione, la voce della palette, i test e2e (lo strumento aperto nasconde il
pannello, il comando lo riporta, ✕ lo riporta, l'ultimo file lo riporta), la guida e le schede. Taglia
**M**, più i punti 2 e 3 sopra.

**Decisioni di Matteo (13/12/2026, sulla sezione G):** approvato lo strumento a tutta finestra come
descritto qui sopra (sidebar e pannello destro via, la barra con **Abort** resta, ✕/`Esc` e l'ultimo file
salvato riportano tutto, il comando del pannello lo riporta per questa volta); **una sola impostazione**,
*Hide Left Sidebar in Conflict View* diventa *Merge tool fills the window*, attiva di default; il
cancellato/modificato con **pulsanti espliciti** che dicono quale lato ha cancellato il file (al posto del
lato vuoto da spuntare). Si fa nella **fase 5b**, con l'intestazione che si sovrappone; la fase 5 si chiude
così com'è.

## Fonti

1. https://github.com/microsoft/vscode/blob/main/extensions/git/src/commands.ts (5a0880be, 13/12/2026)
2. https://github.com/microsoft/vscode/blob/main/extensions/git/src/actionButton.ts
3. https://github.com/microsoft/vscode/blob/main/extensions/git/src/repository.ts
4. https://github.com/microsoft/vscode/blob/main/extensions/git/src/statusbar.ts
5. https://github.com/microsoft/vscode/blob/main/src/vs/workbench/contrib/mergeEditor/browser/view/scrollSynchronizer.ts
6. https://github.com/microsoft/vscode/issues/153186
7. https://github.com/microsoft/vscode/issues/274407
8. https://github.com/desktop/desktop/blob/development/app/src/lib/stores/app-store.ts (55215bf, 11/12/2026)
9. https://github.com/desktop/desktop/blob/development/app/src/ui/multi-commit-operation/base-multi-commit-operation.tsx
10. https://github.com/desktop/desktop/blob/development/app/src/lib/stores/updates/changes-state.ts
11. https://help.gitkraken.com/gitkraken-desktop/branching-and-merging/
12. https://help.gitkraken.com/gitkraken-desktop/guide/
13. https://help.gitkraken.com/gitkraken-desktop/interactive-rebase/
14. https://help.gitkraken.com/gitkraken-desktop/current/
15. https://fork.dev/releasenotes
16. https://www.git-tower.com/help/guides/branches-and-tags/merge-conflicts/mac
17. https://www.git-tower.com/help/guides/commit-history/interactive-rebase/windows
18. https://www.git-tower.com/updates/tower3-mac/stable/releases
19. https://www.jetbrains.com/help/idea/resolve-conflicts.html
20. https://www.jetbrains.com/help/idea/apply-changes-from-one-branch-to-another.html
21. https://github.com/JetBrains/intellij-community/blob/master/platform/diff-impl/src/com/intellij/diff/tools/util/SyncScrollSupport.java
22. https://www.jetbrains.com/help/idea/differences-viewer.html
23. https://www.sublimemerge.com/docs/getting_started
24. https://www.sublimemerge.com/blog/sublime-merge-tips-editing-git-commits
25. https://docs.smartgit.dev/latest/manual/gui/branch/rebase
26. https://docs.smartgit.dev/Latest/Manual/GUI/Branch/Rebase-Interactive
27. https://docs.smartgit.dev/Latest/Manual/GUI/Branch/Merge
28. https://docs.smartgit.dev/latest/manual/gui/branch/conflict-solver
29. https://jira.atlassian.com/browse/SRCTREEWIN-8452
30. Client A, *Git Tutorial #27: What Is a Merge Conflict and How to Resolve It*,
    https://www.youtube.com/watch?v=MzpW-k66XE8 (fotogrammi ogni 4 s fra 0:48 e 2:40).
