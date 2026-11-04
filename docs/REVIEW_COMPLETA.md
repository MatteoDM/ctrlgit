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
| 10 | Git Console | elenco, filtro errori, dettaglio | **Corretto**: le risposte "no" di git (chiave config non impostata, non antenato) erano contate come errori, e ogni comando riuscito che scrive su stderr (push, checkout) come avviso. |
| 1 | Status bar | messaggi | **Corretto**: un errore spariva dopo 5 s, tagliato e nello stesso colore delle notizie; ora rosso, 15 s, testo intero al passaggio del mouse e clic che apre la Git Console. |
| 11 | Settings | tutte le categorie (sotto) | vedi tabella Settings |
| 12 | Tab multi-repository | Ctrl+T/W/Tab | OK (il selettore di cartelle nativo non è verificabile su schermo virtuale) |
| 13 | AI Commit Assistant | provider, modello, endpoint, chiave, convenzione, token, temperatura, test | **Corretto** il layout (vedi Settings). |
| 14 | Git LFS | con git-lfs 3.8.1 reale e un server LFS locale (batch + lock): track, commit, push, clone senza download, pull, fetch, prune, lock/unlock, push bloccato da un lock | **Corretto**: senza git-lfs i pulsanti restavano attivi; il periodo di conservazione del prune non era mai usato (`--recent` lo ignora); l'auto-prune non partiva dopo un pull; un push bloccato da un lock non diceva quale file né di chi; un lock altrui non si poteva togliere; il diff di un file LFS mostrava il puntatore. **Aggiunto**: proprietario e data dei lock, *Force Unlock…* con conferma, *Lock (Git LFS)* nella scheda Files, file non scaricati con *Download Them*, filtro LFS non attivo con *Initialize*, *Refresh*. |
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
| Git LFS | **Corretto** pulsanti senza git-lfs; "30 days"; periodo di conservazione ora applicato. **Aggiunto** stato dei file scaricati, filtro LFS, lock con proprietario e sblocco forzato. |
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

- Git LFS (git-lfs 3.8.1 dalla release ufficiale, checksum verificato, in una cartella di prova;
  configurazione git isolata): un server LFS locale (batch API e API dei lock) con un lock di
  un'altra persona. Push bloccato dal lock → messaggio con file e proprietario; *View Locked
  Files* → *Force Unlock…* → conferma → sbloccato sul server → push riuscito; dalla pagina
  Settings *Refresh*, *Force Unlock* (conferma in linea) e *Unlock* del proprio lock; clone senza
  download → "2 not downloaded" → *Download Them* → file veri; diff di un'immagine PNG in LFS e
  di un binario in LFS con il contenuto vero. Il prune con 5 e 30 giorni toglie e tiene
  l'oggetto atteso (anche nei test, che girano con git-lfs reale dove è installato).

- GitLab e Azure DevOps dal vivo, senza account, con le API REST pubbliche: un repository con
  remote `gitlab.com/gitlab-org/cli` (32 merge request aperte, filtri Open/Merged, bozze
  attenuate, menu, *Checkout* della MR → branch `mr-4314`; fetch automatico di 527 branch
  remoti) e uno con remote `dev.azure.com/dnceng-public/public/_git/dotnet-public-wiki` (nessuna
  PR aperta, *Show all (2)*, menu, *Checkout*). Ne sono uscite tre correzioni: il checkout di
  una PR Azure senza `az` prendeva l'anteprima del merge (`refs/pull/N/merge`), che non è il
  branch della PR e sparisce a PR completata (ora il branch sorgente, come `az`, e un messaggio
  chiaro se è stato cancellato); su GitLab menu e messaggi dicevano *Pull Request* e `#N` (ora
  *Merge Request* e `!N`); le firme SSH non verificabili (`gpg.ssh.allowedSignersFile` non
  impostato, comune nei repository reali) erano un "errore di verifica" rosso senza spiegazione.
- *Test Connection* dal vivo con un token non valido (chiamando la funzione del core, per non
  scrivere token finti nel portachiavi): su Azure DevOps falliva sempre con HTTP 400 (versione
  dell'API solo in anteprima) anche con un token valido, e su un'organizzazione pubblica un
  token sbagliato sarebbe risultato "Connected as Anonymous"; i messaggi 401 di GitHub e GitLab
  parlavano di una pagina di login inesistente e dei permessi di Azure. Tutto corretto, con test.

## Non verificabile qui

Come provarle, passo per passo: `VERIFICHE_MANUALI.md`.

- GitLab e Azure DevOps con account: progetti privati, *Test Connection* con un token valido, i
  CLI `glab` e `az` (non installati). Le loro risposte sono coperte dai test unitari di `forge.rs`.
- Windows e macOS: i test girano in CI su tutti e tre i sistemi; qui solo Linux.
