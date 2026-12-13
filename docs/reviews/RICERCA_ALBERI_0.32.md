# Lo stato aperto/chiuso degli alberi e delle sezioni (0.32, fase 4)

13/12/2026. Ricerca della fase 4 del [piano della 0.32](PIANO_0_32.md), sulla voce di roadmap "lo stato
aperto/chiuso degli alberi e delle sezioni". Tabella approvata da Matteo il 13/12/2026, con Q1 e Q2 come
proposte (in fondo).

I nomi dei client sono i pseudonimi del repository. "n.d." vuol dire che la documentazione non ne parla.
Il comportamento di oggi è letto nel codice di `main` a `c001b46d` e provato nella finestra vera
(schermo virtuale, due repository usa e getta `repoA` e `repoB`).

## Che cosa si è visto nella finestra

1. **Primo ingresso in *Files***: le cartelle di primo livello sono aperte, tutte le altre chiuse
   (`docs`, `src`, `tests` aperte; `docs/guide`, `src/app`, `src/core` chiuse). È il "semi espanso".
2. **Files → Git refs → Files** nello stesso repository: lo stato resta com'era.
3. **repoA → repoB → repoA**: in *Files* di `repoA` la cartella `src`, chiusa prima di uscire, si
   **riapre**: al cambio di repository l'albero si svuota e al ritorno riparte dal primo livello aperto
   (`repo_tabs.rs`, `sidebar/mod.rs` alla riga del cambio di `last_repo_root`).
4. **Git refs**: la cartella di rami `feature` chiusa in `repoA` è **chiusa anche in `repoB`**: lo
   stato delle cartelle è tenuto per percorso, uguale per tutti i repository.
5. **Il filtro di *Files***: mentre si filtra si aprono tutte le cartelle con un risultato, e quando il
   filtro si svuota **restano tutte aperte** (dal codice: `expanded_folders` riceve ogni cartella del
   risultato e non torna più com'era). Anche *Reload Files*, uno *sparse checkout* o una velocizzazione
   rifanno l'apertura del primo livello.
6. **Riavvio**: *Files* torna al primo livello aperto; la sidebar torna su *Git refs*; le sezioni della
   sidebar restano come lasciate (sono in `config.json`), le altre tornano a quelle di partenza.

Probabilmente il "succede qualcosa" di Matteo tornando da *Git refs* è il caso 3 o il caso 5: in
un solo repository il passaggio di scheda da solo non cambia niente.

## Oggi in CtrlGit

| Elemento | Di partenza | Cambio di scheda | Cambio di repository | Riavvio |
| :--- | :--- | :--- | :--- | :--- |
| *Files*, le cartelle | primo livello aperto | resta | **perso**: al ritorno primo livello aperto | primo livello aperto |
| *Files*, dopo un filtro | — | — | — | — (restano aperte tutte le cartelle del risultato) |
| Sezioni della sidebar: LOCAL, REMOTE, PULL REQUESTS, SUBMODULES, WORKTREES | aperte | restano | **uguali per tutti** (un valore solo) | ricordate (`config.json`) |
| Sezioni della sidebar: TAGS, STASHES | chiuse | restano | uguali per tutti | ricordate |
| Cartelle dei rami in *Git refs* (`feature/`, `origin/…`) | aperte | restano | **uguali per tutti** (per percorso) | aperte |
| *Changes* a destra: Conflicts, Unstaged, Staged, Locally Ignored | aperte | restano | uguali per tutti | aperte |
| *Changes* e dettagli del commit: le cartelle (vista ad albero) | tutte aperte | restano | uguali per tutti (per percorso) | tutte aperte |
| *Compare*: file e cartelle | tutte aperte | restano | **per repository** | tutte aperte |
| Scheda della sidebar (*Git refs* / *Files*) | *Git refs* | — | per repository | *Git refs* |
| Categorie dei repository (gestione repository) | aperte | restano | — (sono di tutti) | aperte |

## Che cosa fanno le app di riferimento

| Elemento | Client K | Client A | Client B | Client D | Altri |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Albero dei file del progetto | cartelle **chiuse**, aperta solo la radice; aperte solo i risultati di un filtro [1] | n.d. | n.d. | n.d. | Client L: n.d. [4] |
| … ricordato | **per workspace**, anche fra i riavvii; nascondere e rimostrare la vista tiene l'albero vivo [1][2] | n.d. | n.d. | n.d. | |
| Sezioni della sidebar (rami, remoti, tag, stash…) | — | richiudibili; "quando si cambia scheda ricorda i pannelli chiusi" (7.7.2); stato delle cartelle e dei remoti **per repository** (12.1.0) [5] | "ricorda gli elementi aperti della sidebar **per ogni repository**" (1.31), poi per worktree (2.23) [6] | "la sezione dei tag **non si apre più da sola**" (8.2); la sezione dei rami fissati sì (15.0) [7] | Client C: "lo stato della finestra torna quando si riapre il repository" [8] |
| Cartelle dei rami (`feature/…`) | — | per repository [5] | per repository [6] | cartelle richiudibili; il gruppo si apre dopo aver creato un ramo in esso (8.1) [7][9] | Client C: cartelle, partenza n.d. [8] |
| Gruppi delle modifiche (Merge Changes, Staged, Changes) | **aperti** [3] | richiudibili, partenza n.d. [10] | n.d. | n.d. | Client L: n.d. [11] |
| Cartelle delle modifiche (vista ad albero) | **aperte** [3]; albero o lista da `scm.defaultViewMode`, la scelta ricordata per workspace [3] | n.d. | "ricorda albero o lista alla riapertura" (1.15) [6] | n.d. | |
| … ricordato | per workspace, fra i riavvii (`scm.viewState2`) [3] | | | | |

In breve:
- **L'albero del progetto parte chiuso; le liste delle modifiche partono aperte** (Client K, dal
  codice): nell'albero del progetto si cerca, nelle modifiche si vuole vedere ogni file cambiato.
- **Lo stato si ricorda per repository**, non uno per tutti (Client K per workspace, Client B per
  repository e poi per worktree, Client A per repository).
- Il cambio di scheda, di repository o di vista **non cambia niente**: si ritrova ciò che si era
  lasciato (Client A 7.7.2, Client K che tiene l'albero vivo).
- Le sezioni lunghe e di poco uso (i tag) partono chiuse (Client D 8.2), com'è già in CtrlGit.

## Regola proposta

Una regola sola per ogni albero e sezione:

1. **Di partenza**: l'albero di *Files* ha **tutte le cartelle chiuse**; tutto il resto parte
   **aperto** (le cartelle dei rami, le sezioni dei *Changes* e le loro cartelle, i file e le cartelle di
   *Compare*), tranne le sezioni TAGS e STASHES della sidebar, che partono chiuse come oggi.
2. **Ciò che l'utente apre o chiude si ricorda per repository**: cambiare scheda (*Git refs* ↔ *Files*,
   *Graph* ↔ *Compare* ↔ *Reflog*) o repository e tornare indietro non cambia niente.
3. **Il filtro non tocca lo stato**: mentre si filtra le cartelle con un risultato si vedono aperte;
   svuotato il filtro, l'albero torna com'era prima.
4. *Reload Files*, uno *sparse checkout* o una velocizzazione rileggono i file ma **tengono** le
   cartelle aperte che esistono ancora.
5. *Expand All* / *Collapse All* restano come sono, e valgono per quel repository.

| Elemento | Oggi | Riferimenti | Regola proposta |
| :--- | :--- | :--- | :--- |
| *Files*, le cartelle | primo livello aperto; perso al cambio di repository | Client K: chiuse, per workspace [1] | **chiuse**; ricordate per repository; il filtro non le cambia |
| Sezioni della sidebar | come oggi; un valore per tutti, in `config.json` | Client B, Client A: per repository [5][6]; Client D: tag chiusi [7] | partenza come oggi; **domanda Q2** |
| Cartelle dei rami in *Git refs* | aperte; per percorso, uguali per tutti | Client A, Client B: per repository [5][6] | aperte; ricordate **per repository** |
| Sezioni dei *Changes* (Conflicts, Unstaged, Staged, Locally Ignored) | aperte; uguali per tutti | Client K: aperte [3] | **aperte** (la risposta al dubbio di Matteo: è la regola delle app); ricordate per repository |
| Cartelle dei *Changes* e dei dettagli del commit | aperte; uguali per tutti | Client K: aperte [3] | aperte; ricordate per repository |
| *Compare* | aperte; per repository | — | invariato (segue già la regola) |
| Scheda della sidebar | per repository; *Git refs* al riavvio | — | invariato |
| Categorie dei repository | aperte, per la sessione | — | invariato (la lista è di tutti i repository) |
| Finestra *Sparse Checkout*: le cartelle | chiuse, aperte solo fino a quelle scelte | — | invariato (segue già la regola) |

**Prestazioni.** Lo stato per repository è un insieme di percorsi (le cartelle aperte o chiuse) messo
da parte al cambio di repository insieme al resto di `RepoView` e ridato al ritorno: nessuna lettura di
git o del disco, niente per frame. Con le cartelle chiuse di partenza un repository di 100 000 file
disegna al primo ingresso solo le righe del primo livello; l'albero si ricostruisce solo quando
cambiano i file o il filtro, come oggi. Il filtro tiene da parte lo stato dell'utente invece di
sovrascriverlo.

## Domande per Matteo

Risposte il 13/12/2026: **Q1** solo per la sessione, **Q2** le sezioni restano come oggi.

- **Q1, i riavvii.** Le app che ricordano lo stato lo tengono anche fra i riavvii (Client K, Client B).
  Proposta: **solo per la sessione** (finché CtrlGit è aperto); al riavvio *Files* riparte chiuso e il
  resto aperto. Tenerlo fra i riavvii vuol dire scrivere in `config.json`, per ogni repository, le
  cartelle aperte di *Files* e quelle chiuse altrove: si può fare (con un tetto), ma è stato salvato
  nuovo, non un'impostazione.
- **Q2, le sezioni della sidebar.** Oggi sono **una scelta sola per tutti i repository**, salvata fra
  i riavvii: chi chiude TAGS la trova chiusa ovunque. I riferimenti le tengono per repository.
  Proposta: **lasciarle così** (stessa scelta ovunque, salvata), perché sono le stesse sezioni in ogni
  repository e oggi non "cambiano" al ritorno; in alternativa, per repository come tutto il resto.

### Fonti

1. https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/workbench/contrib/files/browser/views/explorerView.ts (`collapseByDefault`, `workbench.explorer.treeViewState` per workspace)
2. https://code.visualstudio.com/docs/getstarted/userinterface ("Each time you start VS Code, it opens up in the same state it was in when you last closed it")
3. https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/workbench/contrib/scm/browser/scmViewPane.ts (`isSCMTreeElementCollapsedByDefault`, `scm.viewState2`, `scm.defaultViewMode`)
4. https://intellij-support.jetbrains.com/hc/zh-cn/community/posts/207073755/comments/207479479
5. https://help.gitkraken.com/gitkraken-desktop/interface/, https://help.gitkraken.com/gitkraken-desktop/7x/ (7.7.2), https://help.gitkraken.com/gitkraken-desktop/current/ (12.1.0)
6. https://fork.dev/releasenoteswin (1.15, 1.31, 2.20, 2.23) e https://fork.dev/releasenotes (1.0.14)
7. https://www.git-tower.com/updates/tower3-mac/stable/releases (8.1, 8.2, 15.0)
8. https://www.sublimemerge.com/download (build 1070, 1084)
9. https://www.git-tower.com/help/guides/branches-and-tags/overview/mac
10. https://www.gitkraken.com/blog/gitkraken-v3-1
11. https://www.jetbrains.com/help/idea/2022.2/commit-changes-dialog.html
