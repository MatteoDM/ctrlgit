# Review completa dell'app (2026-11-03)

Ogni area della guida (`USER_GUIDE.md`, sezioni 1–17) e ogni categoria di *Settings* è stata
provata nella finestra reale, su repository di prova con remote, upstream, tag annotato,
submodule, immagine, binario, rename, stash e conflitto, e ripassata nel codice. Per ogni voce:
cosa è stato controllato, cosa non andava e cosa è stato fatto. Le correzioni sono coperte da
test (unit, integrazione del core, e2e della UI) ed elencate in `CHANGELOG.md` sotto
*Unreleased*.

Legenda: **OK** nessun problema trovato · **Corretto** problema trovato e risolto ·
**Aggiunto** mancanza colmata.

## Osservazioni segnalate

| Osservazione | Esito |
| :--- | :--- |
| Compare senza edit mode (solo tasto destro) | **Aggiunto**: edit mode nel tab stesso (matita nella barra, nell'header del file, *Edit File* nel menu), Ctrl+S, Alt+↑/↓, Esc torna allo stream sul file. |
| Frecce nel Compare: la lista non segue la selezione | **Corretto**: le frecce seguono l'ordine della lista (filtro e cartelle chiuse compresi) e la lista scorre sul file. |
| Elenchi in generale | **Corretto** il Reflog (selezionava tutte le voci dello stesso commit); inspector, graph e Settings già corretti. Ordine naturale (`f2` prima di `f10`) uguale in alberi, liste, stream e frecce. |
| Stash: tornando indietro non si capisce quale fosse | **Corretto**: inspector intestato `stash@{N}` con Apply/Pop/Branch/Drop e *Saved on*; riga evidenziata nella sidebar; la barra del diff dice da dove viene il file. |
| Multi-selezione delle stash per eliminarle | **Aggiunto**: Ctrl/Shift+click e Canc nella sidebar, con una conferma; esteso a branch locali, branch remoti e tag (anche Push). |

## Sezioni della guida

| # | Area | Controllato | Esito |
| :--- | :--- | :--- | :--- |
| 1 | Workbench (tab, toolbar, pannelli, status bar) | tab Graph/Compare/Reflog/Changes, toolbar con badge Push ↑N, ridimensionamento pannelli | OK |
| 2 | Graph e navigazione | colonne, corsie, chip dei ref, ricerca Ctrl+F, frecce, selezione multipla | **Corretto**: in finestra stretta le corsie venivano tagliate (pallini dei commit invisibili) prima di nascondere Author/Date; ora il graph ha la precedenza. |
| 2 | Menu del commit | tutte le voci | **Corretto**: *Fast-forward*, *Merge into*, *Rebase onto* e *Checkout (align)* offerti anche quando git li rifiuta o non fanno nulla; etichetta "from origin" fissa. **Aggiunto**: *Compare with HEAD*, *Compare with Working Tree*. |
| 3 | Branch, tracking, fast-forward | menu branch locale/remoto, drag & drop, solo/hide | **Corretto** le stesse voci inutili nel menu dei branch remoti. **Aggiunto** *Compare with current* / *with upstream*. Eliminazione di un branch remoto ora confermata. |
| 3 | Tag | menu sidebar e graph, dettagli, push | **Aggiunto** *Delete Tag from Remote…* e *Compare* nella sidebar; eliminare un tag (non annullabile con Undo) chiede conferma. |
| 4 | Diff e staging parziale | unified/split, wrap, whitespace, encoding, selezione righe, hunk | OK. **Corretto**: un rename senza modifiche (o un cambio di soli permessi) mostrava un diff vuoto: ora lo dice. |
| 4 | Commit details | lista file, padri, autore | **Corretto**: i rename apparivano come cancellazione + aggiunta; ora `old → new` (in-process e git danno lo stesso risultato). |
| 5 | Stash | apply/pop/drop/branch, per file, untracked | vedi osservazioni sopra |
| 6 | Merge, conflitti, rebase, cherry-pick, reword, bisect | merge in conflitto dal menu, editor A/B/output, rerere, abort; editor del rebase interattivo; bisect dal menu | OK. **Corretto**: lo stop su conflitti veniva riportato come "Merge failed: Recorded preimage…"; ora "Stopped on N conflicted files: resolve them…". |
| 7 | Push e force push con lease | push con upstream, rifiuto, force | OK (coperto dai test `test_push_ops`) |
| 8 | Worktree | dialog Add Worktree, cartella, submodule | **Aggiunto**: file da copiare e cartelle da collegare nei nuovi worktree (`worktrees.copyFiles/linkFolders`, prima chiavi morte). |
| 9 | Submodule | sezione, menu, sync/update, badge | OK |
| 10 | Git Console | elenco, filtro errori, dettaglio | **Corretto**: le risposte "no" di git (chiave config non impostata, non antenato) erano contate come errori. |
| 11 | Settings | tutte le categorie (sotto) | vedi tabella Settings |
| 12 | Tab multi-repository | Ctrl+T/W/Tab | OK (il selettore di cartelle nativo non è verificabile su schermo virtuale) |
| 13 | AI Commit Assistant | provider, modello, endpoint, chiave, convenzione, token, temperatura, test | **Corretto** il layout (vedi Settings). |
| 14 | Git LFS | stato, cache, pattern | **Corretto**: senza git-lfs i pulsanti restavano attivi e fallivano. |
| 15 | Command palette e Quick Open | comandi, scorciatoie, apertura file | **Aggiunto** *Compare Branches, Tags or Commits*; etichetta Pull fedele alla modalità scelta. **Corretto**: Quick Open e Files mostravano i nomi non ASCII tra virgolette (inapribili) e i submodule come file. |
| 16 | Reflog | selezione, frecce, menu, aggiornamento | **Corretto** (vedi osservazioni) |
| 17 | Diff di immagini ed hex | 2-Up/Swipe/Onion Skin, hex | OK |
| — | Compare | revisioni, stream, lista, errori | **Corretto**: compare a ogni tasto, errore mostrato come "No differences", popup dei ref tagliato. **Aggiunto**: navigazione da tastiera nel picker, stash e *Working Tree* come revisioni. |
| — | Clone | dialog | **Corretto**: avviso "cartella non vuota" prima di aver scelto il nome. |
| — | Cronologia file | follow dei rename | **Corretto** per nomi non ASCII. |

## Settings

| Categoria | Esito |
| :--- | :--- |
| General (backend, git, pull, checkout, remote, merge tool) | OK |
| Appearance (temi, colori, dimensioni) | OK |
| Git & Identity (autore, credenziali, hook) | OK |
| Cloud & Forge Integrations | OK |
| Graph View (storia, colonne, formato data) | OK |
| Submodules & Worktrees | **Aggiunto** *Files for New Worktrees*. |
| Git LFS | **Corretto** pulsanti senza git-lfs; "30 days". |
| Diff & Blame | OK |
| Editor & Line Endings | OK |
| Confirmations | Chiarito cosa chiede sempre conferma (tag, più branch, branch remoto). |
| AI Commit Assistant | **Corretto** convenzione che usciva dal pannello e slider invisibili; "300 tokens". |
| Shortcuts | **Aggiunte** le nuove scorciatoie (multi-selezione nella sidebar). |

Chiavi di configurazione: tutte quelle di `AppConfig` sono esposte in Settings o lette dall'app,
tranne quelle di stato interno (larghezze, ultima repo, schema). Le 13 chiavi che nessuna parte
dell'app leggeva sono state tolte dal modello; un `config.json` che le contiene si carica e le
riscrive intatte.

## Verificato dal vivo con servizi reali

- Pull request (GitHub, `gh` con l'account dell'utente): il pannello si carica sul repository
  reale; il repository non ha pull request, quindi è stato visto il caso vuoto (le righe sono
  coperte dai test e2e). Senza accesso a `gh` il messaggio d'errore ora si legge per intero.
- AI Commit Assistant (Anthropic tramite la CLI `claude`): *Test Connection* risponde, e
  *AI Generate* scrive titolo e descrizione per le modifiche in stage.
- Dialog nativi: con il portal GTK avviato sullo schermo virtuale, *File → Open Repository…*
  apre il selettore di cartelle di sistema; la cartella scelta si apre in una nuova tab.
- File manager ed editor esterno: con `xdg-open` e un editor sostituiti da script che
  registrano gli argomenti, *Folder* / *Reveal in File Manager* e *Editor* / *Open in …*
  passano il percorso giusto. Ne è uscita una correzione: l'editor era chiamato con il suo
  comando intero (percorso compreso) invece che con il nome del programma.

## Non verificabile qui

- Git LFS reale (oggetti scaricati da un server LFS): git-lfs non è installato e scaricarlo non
  era consentito. Verificati il caso senza git-lfs (pulsanti disattivati, messaggio
  d'installazione) e, con un `git-lfs` fittizio che registra i comandi, ogni pulsante della
  pagina: *Initialize* (`install --local`), *Track Pattern* (`track`, il pattern compare con
  *Untrack*), *Prune* (`prune --recent`), *Pull* (`pull`), *Fetch All* (`fetch --all`).
- GitLab e Azure DevOps dal vivo: richiedono account. Le risposte (`glab mr list`, API di Azure
  cloud e on-premise), il riconoscimento del provider dai remote e gli errori HTML sono coperti
  dai test unitari di `forge.rs`.
- Windows e macOS: i test girano in CI su tutti e tre i sistemi; qui solo Linux.
