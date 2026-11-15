# Piano: Bitbucket nelle PR e nella CI, creare la PR nell'app, letture in process sui repository enormi

Stato: **da iniziare** (scritto il 15 novembre 2026, su `main` a `64965fa`). Una fase = un commit
su `main`. Sono le tre voci ad alta priorità della roadmap (`docs/ROADMAP.md`, sezione 1).

| Fase | Stato |
|------|-------|
| 1 | da fare: Bitbucket Cloud e Data Center riconosciuti come forge; elenco e checkout delle PR |
| 2 | da fare: stato della CI su Bitbucket Cloud e Data Center |
| 3 | da fare: creare una PR via API, per i 5 servizi (core) |
| 4 | da fare: finestra *Create Pull Request* (UI) |
| 5 | da fare: status in process con `skip-worktree` (checkout sparse senza indice sparse), con le misure |
| 6 | da fare: status in process con indice sparse (se la fase 5 dice che conviene) |
| 7 | da fare: fsmonitor e untracked cache nelle letture in process (se la fase 5 dice che conviene) |
| 8 | da fare: chiusura (finestra vera, `verify`, Linux su omarchy, documenti, account reali) |

## 1. Da dove si parte (il codice al 15 novembre 2026)

### Forge, PR e CI
- `crates/ctrlgit-core/src/forge.rs`: `ForgeProvider` ha `GitHub`, `GitLab`, `AzureDevOps`, `None`.
  `parse_forge_url` riconosce il servizio **dal nome dell'host** (`gitlab`, `github`,
  `dev.azure.com` / `visualstudio.com` / `/_git/`): `bitbucket.org` dà `None`, e così ogni server
  aziendale con un nome qualunque (`git.azienda.it`), anche un GitHub Enterprise o un GitLab
  Self-Managed già configurato in Settings.
- Le PR (`list_pull_requests`, `checkout_pull_request*`) passano da `gh` / `glab` / `az` se ci
  sono, altrimenti dalle REST API con un curl proprio di `forge.rs` e il token di
  `get_saved_forge_token`.
- `crates/ctrlgit-core/src/ci_status.rs`: `read_ci_status` per GitHub (check runs + statuses),
  GitLab (pipeline), Azure (statuses); `ForgeProvider::None` è un errore. Cache con limite
  (`CiCache`, 2 MiB), pause per rate limit e per "serve un account".
- `crates/ctrlgit-core/src/hosting/`: il modulo del piano Clone/SSH/Init. Conosce già **gli
  8 servizi**, Bitbucket compreso (`bitbucket.rs`: Cloud su `api.bitbucket.org/2.0`, Data Center
  su `<server>/rest/api/1.0`), con `HostingApi` e `Credential` che sanno firmare le richieste
  (Bitbucket Cloud: `Basic email:token` per gli API token, Bearer per OAuth/GCM; Data Center:
  Bearer). È il posto giusto per le nuove chiamate a Bitbucket, invece di un altro curl in
  `forge.rs`.
- Creare una PR oggi: `CtrlGitApp::create_pull_request_web` (`crates/ctrlgit-ui/src/app.rs`)
  costruisce l'URL della pagina di confronto del servizio e apre il browser; il servizio è quello
  del remoto di `base`, poi di `head`, poi `origin`. Chiamato da `app/actions.rs` (menu dei
  branch e prompt della base).

### Letture in process (gix 0.90, gix-status 0.37, gix-index 0.58)
- `crates/ctrlgit-core/src/git/inproc.rs`, `status_porcelain`: stesso output di
  `git status --porcelain=v1 -z --untracked-files=all --ignore-submodules=dirty`, senza
  scrivere l'indice. **Ripiega su git** (chiamato da `repo.rs`) quando l'indice è sparse
  (`index.is_sparse()`), quando una voce ha `SKIP_WORKTREE`, `ASSUME_VALID` o `INTENT_TO_ADD`,
  con `status.renames=copies`, con più di 64 voci dallo stat vecchio, con path non UTF-8.
- Quindi in un checkout sparse (che ha sempre voci `skip-worktree`) **ogni refresh avvia
  `git status`**: su Windows con l'antivirus è il costo che il progetto vuole evitare.
- gix-status salta già da solo le voci con `SKIP_WORKTREE`, `ASSUME_VALID`, `UPTODATE`,
  `FSMONITOR_VALID` (`index_as_worktree/function.rs`): il ripiego di CtrlGit è prudenza (non
  era verificato che l'output fosse identico a git), non un limite di gix.
- gix-index legge le estensioni `FSMN` (fsmonitor) e `UNTR` (untracked cache), ma gix-status
  non le usa: non chiede al daemon fsmonitor cosa è cambiato e percorre tutta la cartella per
  gli untracked. git, con `core.fsmonitor=true` (che CtrlGit propone da *Repository → Speed
  Up*), li usa.
- Le voci "directory sparse" di un indice sparse non sono file: gix dovrebbe confrontarle con
  l'albero di HEAD come albero, non come blob. Da verificare cosa fa gix-status 0.37 oggi.

## 2. Cosa fanno gli altri client

- **GitKraken**: PR di GitHub, GitLab, Bitbucket (Cloud e DC), Azure nel pannello a sinistra;
  CI come icona sul commit e sulla PR; *Create Pull Request* dal menu del branch o trascinando
  un branch su un altro: titolo, descrizione (con il template del repository), base, assegnatari,
  reviewer, label, bozza. Se il branch non è pubblicato, lo pubblica prima.
- **GitHub Desktop**: *Create Pull Request* apre il browser; se il branch non è pubblicato o ha
  commit non inviati, offre *Publish branch* / *Push* prima.
- **Tower**: dialogo *Create Pull Request* con titolo, descrizione, base, bozza, per GitHub,
  GitLab, Bitbucket, Azure.
- **Fork**: PR e CI di GitHub, GitLab, Bitbucket; crea la PR nel browser.
- **VS Code (estensione GitHub Pull Requests)**: crea la PR in un pannello, titolo dal commit se
  ce n'è uno solo, descrizione dal template `.github/pull_request_template.md`.

Le API per creare una PR:
- GitHub: `POST /repos/{owner}/{repo}/pulls` (`title`, `body`, `head`, `base`, `draft`); da un
  fork `head` è `owner:branch`.
- GitLab: `POST /projects/:id/merge_requests` (`source_branch`, `target_branch`, `title`,
  `description`; la bozza è il prefisso `Draft:` nel titolo; da un fork `target_project_id`).
- Azure DevOps: `POST {org}/{project}/_apis/git/repositories/{repo}/pullrequests` (`sourceRefName`,
  `targetRefName`, `title`, `description`, `isDraft`).
- Bitbucket Cloud: `POST /2.0/repositories/{workspace}/{repo}/pullrequests` (`title`,
  `description`, `source.branch.name`, `destination.branch.name`, `draft`).
- Bitbucket Data Center: `POST /rest/api/1.0/projects/{p}/repos/{r}/pull-requests` (`fromRef`,
  `toRef`, `title`, `description`; `draft` dalla 8.18).

Le API per la CI di Bitbucket: Cloud `GET /2.0/repositories/{ws}/{repo}/commit/{sha}/statuses`
(comprende Bitbucket Pipelines); Data Center `GET /rest/build-status/1.0/commits/{sha}` (le
versioni recenti anche `/rest/api/latest/projects/{p}/repos/{r}/commits/{sha}/builds`).

Le PR di Bitbucket da fare checkout: Data Center pubblica `refs/pull-requests/{id}/from`;
Bitbucket Cloud **non** pubblica ref per le PR: si fa fetch del branch sorgente (dal fork, se la
PR viene da un fork, con il suo URL di clone).

## 3. Fasi (un commit ciascuna)

| # | Fase | Contenuto | Test | Skill |
|---|------|-----------|------|-------|
| 1 | **Bitbucket come forge (core + UI)** | `ForgeProvider::Bitbucket` e `BitbucketDataCenter` (nome, voce "Pull Request"); riconoscimento: `bitbucket.org`, e i server dagli account configurati in Settings (decisione 1) e dalla forma degli URL di Data Center (`/scm/<progetto>/<repo>`, SSH sulla porta 7999); token da `get_saved_forge_token` / account di Settings, firmato con `hosting::Credential`; elenco PR con filtri di stato e paginazione; checkout (DC: `refs/pull-requests/{id}/from`; Cloud: branch sorgente, anche da fork); URL web per creare la PR (`/pull-requests/new?source=…&dest=…` su Cloud, `/compare` su DC); ogni `match` su `ForgeProvider` nella UI | `parse_forge_url` con URL HTTPS/SSH di Cloud e DC; server finto (`test_http.rs`) per elenco, paginazione, 401/403/404/HTML; e2e headless dell'elenco PR | `add-git-operation`, `git-semantics`, `feature-completeness`, `write-tests` |
| 2 | **CI su Bitbucket** | `read_ci_status` per Cloud e DC: stati (`SUCCESSFUL`, `FAILED`, `INPROGRESS`, `STOPPED`) verso `CiState`, link alla build, paginazione, rate limit di Bitbucket Cloud (429), pause e cache come gli altri | risposte JSON finte, e2e del segno sul commit e sulla PR (`e2e_tests/ci.rs`) | `performance` (nessuna richiesta nel frame), `write-tests` |
| 3 | **Creare una PR via API (core)** | `forge::create_pull_request(info, head, base, title, body, draft)` per GitHub/GHE, GitLab/SM, Azure/Server, Bitbucket Cloud/DC; PR da fork; risposta: numero e URL; errori parlanti (token senza permesso di scrittura, PR già aperta per quei branch: restituisce quella, branch inesistente sul server); il template della descrizione (`.github/pull_request_template.md`, `.gitlab/merge_request_templates/Default.md`, `docs/`, radice; Azure `.azuredevops/`); titolo e descrizione proposti dai commit `base..head` | server finto per i 5 servizi, compresi 409/422 "già esiste"; template letti da repository temporanei | `add-git-operation`, `git-semantics`, `write-tests` |
| 4 | **Finestra Create Pull Request (UI)** | dal menu del branch, dalla toolbar e dalla palette (*Branch: Create Pull Request…*); titolo, descrizione (editor multiriga), base con ricerca, bozza; il branch non pubblicato o avanti rispetto al remoto si pubblica prima (decisione 3); prerequisiti detti prima (nessun account → link a *Settings → Integrations*; token senza scrittura → spiegato); a PR creata: link, *Open in Browser*, l'elenco PR si aggiorna; *Open on Web* resta come alternativa; tutto in background, annullabile | e2e headless: apertura, valori proposti, invio a un server finto, push prima della creazione, errori | `feature-completeness`, `git-semantics`, `write-tests`, `run-app` |
| 5 | **Status in process con `skip-worktree`** | misura prima (repository di prova con checkout sparse cone, decine di migliaia di file: tempo del refresh, processi git avviati, su questa macchina e annotato per Windows con antivirus); poi togliere il ripiego per `SKIP_WORKTREE` (e `ASSUME_VALID` se l'output coincide) quando l'indice non è sparse; confronto con `git status` su tutti i casi (file sparse presenti sul disco, untracked fuori dal cono, rename, conflitti); misura dopo. Conclude con i numeri che decidono se fare le fasi 6 e 7 | test di equivalenza con git su repository temporanei sparse; benchmark esistenti | `performance`, `git-semantics`, `write-tests` |
| 6 | **Indice sparse in process** | le voci "directory sparse" confrontate con l'albero di HEAD senza espanderle; ripiego su git solo per i casi che gix non copre; se gix-status 0.37 non lo permette, la fase lo dice con le prove e si chiude con il ripiego documentato | equivalenza con `git status` con `index.sparse=true` | `performance`, `write-tests` |
| 7 | **fsmonitor e untracked cache in process** | secondo la decisione 4: chiedere al daemon fsmonitor di git (`git fsmonitor--daemon`, named pipe su Windows, socket Unix su macOS) i path cambiati dal token salvato nell'estensione `FSMN`, e controllare solo quelli; l'untracked cache `UNTR` per non percorrere le cartelle invariate; sempre ripiego su git se il daemon non risponde | daemon reale nei test dove c'è (Windows, macOS), equivalenza con git, misure prima/dopo | `performance`, `write-tests` |
| 8 | **Chiusura** | `run-app` nella finestra vera (PR Bitbucket e creazione PR su un repository di prova, sparse checkout grande), `verify` completo, suite Linux su omarchy, `docs/ARCHITECTURE.md` riletto, roadmap aggiornata (voci fatte nel `CHANGELOG.md`, verifiche dal vivo rimaste in sezione 2) | tutta la suite | `verify`, `run-app` |

Ogni fase aggiorna `CHANGELOG.md` (`[Unreleased]`), `README.md` e `docs/USER_GUIDE.md` per ciò che
l'utente vede, `docs/ARCHITECTURE.md` per i moduli nuovi, e passa la skill `verify`.

**Non fanno parte del piano**: review e commenti delle PR nell'app (esclusi per scelta nella
roadmap), assegnatari / reviewer / label nella creazione (si possono aggiungere dopo), la
descrizione della PR scritta dall'AI (voce a parte nella roadmap), Bitbucket Pipelines oltre il
loro stato (log, riavvio).

## 4. Decisioni per Matteo (prese il 15 novembre: sezione 5)

1. **Riconoscere i server aziendali dagli account di Settings** (consigliato): un remoto il cui
   host è quello di un account configurato (Bitbucket DC, ma anche GitHub Enterprise, GitLab
   Self-Managed, Azure DevOps Server) prende il servizio di quell'account, anche se il nome
   dell'host non dice niente. Oggi un GHE su `git.azienda.it` non ha né PR né CI. In alternativa
   solo `bitbucket.org` e gli URL `/scm/` di Data Center.
2. **Creare la PR**: solo REST API con l'account di Settings (consigliato: un solo percorso,
   stessi errori per tutti) oppure anche `gh pr create` / `glab mr create` quando l'account manca
   e la CLI è autenticata.
3. **Branch non pubblicato o con commit non inviati**: la finestra lo dice e offre *Publish and
   Create* (consigliato, come GitHub Desktop e GitKraken) oppure blocca con un messaggio.
4. **fsmonitor in process (fase 7)**: farlo solo se le misure della fase 5 mostrano che su un
   repository grande lo status in process senza fsmonitor è più lento di `git status` con
   fsmonitor (consigliato); oppure farlo comunque; oppure toglierlo dal piano.
5. **Ordine**: Bitbucket → PR → repository enormi (consigliato: la creazione della PR nasce
   subito per i 5 servizi) oppure repository enormi prima, perché è la voce che pesa sul tuo PC
   aziendale.

## 5. Decisioni prese

### Prima di cominciare (15 novembre 2026)

1. **Server aziendali dagli account**: sì. Un remoto il cui host è quello di un account in
   *Settings → Integrations* prende il servizio di quell'account (Bitbucket DC, GitHub
   Enterprise, GitLab Self-Managed, Azure DevOps Server), oltre al riconoscimento dal nome.
   Si fa in fase 1.
2. **Creare la PR**: solo REST API con l'account di Settings, niente `gh pr create` /
   `glab mr create`.
3. **Branch non pubblicato o avanti**: la finestra offre *Publish and Create* (push, con `-u`
   se manca l'upstream, poi la PR).
4. **fsmonitor (fase 7)**: ancora da decidere, con le misure della fase 5.
5. **Ordine**: Bitbucket → PR → repository enormi, come nella tabella.

Le decisioni prese durante ogni fase vanno qui sotto, in una sezione "Decisioni prese per la
fase N" con la data.

## 6. Punti aperti

- I token di Git Credential Manager: su GitHub (`repo`) bastano per creare una PR; su GitLab no
  (solo `read_repository write_repository`, serve un PAT con `api`); su Bitbucket Cloud non è
  verificato che lo scope del consumer di GCM comprenda `pullrequest:write`. La fase 3 lo dice
  all'utente prima dell'invio, non dopo l'errore.
- Bitbucket non è mai stato provato con un account reale (roadmap, sezione 2): le fasi 1–4 si
  fanno su server finti; la prova vera va in fase 8 se c'è un account, altrimenti resta in
  roadmap.
