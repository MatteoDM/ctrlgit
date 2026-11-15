# Piano: Bitbucket nelle PR e nella CI, creare la PR nell'app, letture in process sui repository enormi

Stato: **concluso** il 15 novembre 2026 (fasi 1–8; suite Linux su omarchy verde con le correzioni
entrate in `46eaa0b`) (scritto il 15 novembre 2026, su `main` a `64965fa`). Una fase = un commit
su `main`. Sono le tre voci ad alta priorità della roadmap (`docs/ROADMAP.md`, sezione 1).

| Fase | Stato |
|------|-------|
| 1 | fatta: Bitbucket Cloud e Data Center riconosciuti come forge (nome, forma degli URL, server degli account di Settings anche per GHE / GitLab SM / Azure Server); elenco PR con stati e pagine, checkout (DC `refs/pull-requests`, Cloud branch sorgente o fork), pagina web di creazione, nota "serve un account" (15 novembre 2026) |
| 2 | fatta: CI di Bitbucket Cloud (commit statuses, Pipelines compreso) e Data Center (build-status 1.0, ripiego sui `builds` del repository) con `HostingApi` e l'account delle PR; STOPPED/CANCELLED falliti, UNKNOWN neutro; paginazione, 100 check al massimo; 50 commit l'ora senza token su Cloud; hash corto delle PR di Cloud completato in process (15 novembre 2026) |
| 3 | fatta: `forge::create_pull_request` via REST con l'account di Settings per GitHub/GHE, GitLab/SM, Azure/Server, Bitbucket Cloud/DC (bozza, fork tranne Azure, PR già aperta restituita, errori parlanti, scope di GitLab detti prima dell'invio); `propose_pull_request` (titolo e descrizione dai commit e dai template, letti in process); `branch_publication` per *Publish and Create* (15 novembre 2026) |
| 4 | fatta: finestra *Create Pull Request* (*Create Merge Request* su GitLab) dal menu di ogni branch, dal trascinamento e dalla palette; base con ricerca, titolo e descrizione proposti, template, bozza, contatore di Azure; *Publish and Create* con il push del repository; prerequisiti detti all'apertura; annullabile; link e *Open in Browser*, elenco PR riletto; *Open on Web* dentro la finestra (15 novembre 2026) |
| 5 | fatta: status di un checkout sparse letto in process (le voci `skip-worktree` saltate come fa git; a git solo un file `skip-worktree` presente sul disco e l'indice sparse); `bench_repos.py sparse` e `bench_status`: 330 → 30 ms, 2 → 0 processi git (15 novembre 2026) |
| 6 | fatta: indice sparse letto in process (le cartelle sparse espanse in memoria nei file dei loro alberi, `skip-worktree`, come `ensure_full_index` di git): 188 → 58 ms, 2 → 0 processi git (15 novembre 2026) |
| 7 | fatta: con `core.fsmonitor` acceso il refresh misura la lettura in process e `git status` nel repository e usa la più veloce, rimisurando l'altra ogni 20 letture (`git/status_choice.rs`); senza fsmonitor niente cambia (15 novembre 2026) |
| 8 | fatta: finestra vera (checkout sparse con indice sparse, PR e *Create Pull Request* su un remoto Data Center), `verify` verde, roadmap aggiornata con i punti aperti; Linux su omarchy: 1439 passati, 0 falliti, 13 ignorati, dopo tre correzioni (`46eaa0b`); nessun account reale (15 novembre 2026) |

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
4. **fsmonitor (fase 7)**: deciso il 15 novembre con le misure della fase 5: la strada piccola.
   Quando il repository ha `core.fsmonitor` acceso **ed è grande** (soglia di voci dell'indice
   fissata con le misure), lo status del refresh passa a `git status`, che chiede al daemon solo i
   file cambiati; altrimenti resta in process (su un repository piccolo un processo git sarebbe una
   regressione). Il client fsmonitor in process (named pipe / socket) non si fa: torna in roadmap
   alla chiusura. La fase 6 si fa (consigliata, nessuna obiezione).
5. **Ordine**: Bitbucket → PR → repository enormi, come nella tabella.

Le decisioni prese durante ogni fase vanno qui sotto, in una sezione "Decisioni prese per la
fase N" con la data.

### Decisioni prese per la fase 1 (15 novembre 2026)

1. **Host configurato per due servizi** (chiesto a Matteo): decide la porta. Se la porta
   dell'URL HTTPS del remoto è quella di uno solo dei servizi, vale quello; altrimenti (SSH, porta
   che non coincide) decide la forma dell'URL (`/scm/`, SSH sulla porta 7999) e il nome
   dell'host; se nemmeno quelli dicono niente, nessun servizio.
2. **Account o nome** (chiesto a Matteo): vince l'account. `github.azienda.it` configurato come
   GitLab Self-Managed è GitLab.
3. **Dove vive il dato degli account**: in memoria (`forge::known_forge_hosts`), sostituito da
   `remember_forge_hosts` a ogni `load_config_checked` e `save_config`. Così `parse_forge_url`
   resta con la sua firma, i chiamanti per frame (menu del branch, contesto della palette) non
   leggono file, e il thread in background vede gli stessi server. Contano solo i server
   **abilitati** di `custom_hosts`; i servizi cloud restano riconosciuti dal nome.
4. **Host e path di un remoto sul server di un account**: per GitHub Enterprise, GitLab
   Self-Managed e Bitbucket DC l'host diventa l'indirizzo del server dall'account (porta HTTPS e
   path compresi: `git.corp:8443/bitbucket`) e il path quello che chiede l'API (tolti il path del
   server e `scm/`); così un GitLab sotto `/gitlab` o un DC raggiunto via SSH hanno l'API giusta.
   Azure DevOps Server tiene host e path dell'URL come prima (collezione e progetto si leggono da
   lì).
5. **Riconoscimento dal nome, aggiunte**: `bitbucket.org` (e `altssh.bitbucket.org`, SSH sulla
   443) → Bitbucket Cloud; `…/scm/<progetto>/<repo>` su HTTP(S), SSH sulla porta 7999 o
   `bitbucket` nel nome → Data Center. I nomi `gitlab` / Azure / `github` vengono prima della forma
   dell'URL.
6. **Elenco**: fino a 100 PR (due pagine da 50), le più recenti prima; su Cloud si chiedono
   esplicitamente tutti gli stati (senza `state` Bitbucket dà solo le aperte); DECLINED e
   SUPERSEDED sono *Closed*. Un token rifiutato (401) si riprova senza token (repository
   pubblico); senza account l'errore dice quale account aggiungere.
7. **Checkout**: solo git (Bitbucket non ha una CLI usata da CtrlGit). Cloud da fork: URL del fork
   costruito dal `workspace/repo` della PR (controllato: due parti, solo caratteri ammessi), via
   SSH se il remoto del repository è SSH; il nome del branch dato dal server è controllato prima di
   finire in un refspec. Nuovo campo `PullRequestItem::head_repo` (il fork; vuoto per lo stesso
   repository) e quinto argomento `source_repo` di `checkout_pull_request`.
8. **Pagina di creazione su DC**: `/projects/<P>/repos/<r>/pull-requests?create&sourceBranch=…&targetBranch=…`
   (`/users/<u>/…` per i repository personali), cioè la pagina che apre il suggerimento di DC dopo
   un push, al posto di `/compare` scritto nel piano. Gli URL di tutti i servizi sono ora
   costruiti nel core (`forge::create_pull_request_url`) e testati.
9. **Prerequisito detto prima**: senza un account per quel server, in cima a PULL REQUESTS una
   nota con **Add Account…** (Settings → Cloud & Forge Integrations), calcolata dai remoti e dalla
   config in memoria a ogni refresh e a ogni lettura delle PR. Su Cloud compare anche per un
   repository pubblico (è informativa: si vedono solo le PR dei repository pubblici).
10. **CI di Bitbucket** (fase 2): `ForgeProvider::reads_ci_status` è falso per Bitbucket, quindi
    niente segni né letture; *Git: Refresh CI Status* dice "CtrlGit does not read Bitbucket's CI
    status yet"; `read_ci_status` restituisce un errore chiaro.

### Decisioni prese per la fase 2 (15 novembre 2026)

1. **STOPPED e CANCELLED** (chiesto a Matteo): ✗ fallita, come `cancelled` di GitHub e
   `canceled` di GitLab in CtrlGit, anche se Bitbucket la disegna grigia e il suo merge check non
   la conta (BCLOUD-23389). Il tooltip dice *stopped* / *cancelled* accanto al nome. `UNKNOWN` (DC
   8.0+) e ogni stato nuovo sono neutri (○). Per GitKraken e Fork non si è trovato niente di
   documentato.
2. **API di Data Center**: `GET /rest/build-status/1.0/commits/{sha}` per primo. Elenca tutte le
   build del commit su ogni versione (da Stash a DC 9); è deprecata, ma Atlassian non ha dato un
   GET equivalente: il `GET /rest/api/latest/projects/{p}/repos/{r}/commits/{sha}/builds` delle
   versioni 7.4+ nella documentazione chiede la `key` di una build (BSERV-19724 chiede proprio un
   elenco). Il secondo si usa solo se il primo risponde 404/405/410 senza pagina HTML (risorsa
   tolta da una versione futura).
3. **Come si firmano le richieste**: `ci_status::CiAccess`, trovato una volta per lotto sul thread
   della CI: per Bitbucket `forge::bitbucket_api` (lo stesso delle PR: account di Settings, token di
   GCM senza finestra, password del portachiavi), perché un API token di Cloud va con l'email
   dell'account (Basic), che il solo token di `ci_token` non sa dire; per gli altri servizi
   `ci_token` come prima. `read_ci_status(info, sha, token, cancel)` resta per i chiamanti con un
   token solo (su Bitbucket lo manda come Bearer). Un token rifiutato (401) si lascia per il resto
   della lettura e si riprova senza, come su GitHub.
4. **Risposte non valide**: si passa da `HostingApi::get_answer` (nuovo: la risposta qualunque sia
   lo stato) e da `answer_error`, come per gli altri: 429 → pausa per rate limit; 401/404 o pagina
   HTML → "serve un account" (pausa finché non se ne aggiunge uno); 403 e il resto → errore del
   commit. Il link `next` di Cloud si segue solo sulla stessa API.
5. **Limiti**: al massimo 100 check per commit (`pagelen=100` / `limit=100`, poi *truncated*), 10
   pagine al massimo. Senza token su Bitbucket Cloud al massimo 50 commit l'ora
   (`unauthenticated_reads_per_hour`: Cloud ne permette 60 a un indirizzo senza token, una
   richiesta a commit più l'elenco delle PR); Data Center non ha un limite noto.
6. **Pagina aperta dal segno**: la pipeline fallita (o in corso) se è su bitbucket.org; le build
   di Data Center stanno quasi sempre su un altro server (Jenkins, Bamboo), quindi si apre la
   pagina del commit su Bitbucket (`/projects/<P>/repos/<r>/commits/<sha>`, `/users/<u>/…` per i
   repository personali), che le elenca. Nessuna pagina di un altro server, come per gli altri.
7. **Hash corto delle PR di Cloud** (punto aperto della fase 1): `forge::complete_head_commits`
   completa i 12 caratteri con gix (`inproc::resolve_commit`, nessun processo git) dopo l'elenco,
   se il repository ha il commit; così il segno della PR e quello del grafo condividono uno stato.
   Se il commit non c'è (PR da un fork non scaricato) resta corto e si chiede a Bitbucket con quello.
8. **Palette**: tolto il campo `ci_forge` di `PaletteContext` e la frase "does not read
   Bitbucket's CI status yet"; *Git: Refresh CI Status* ora dipende solo da un remoto di un servizio
   e dall'impostazione.

### Decisioni prese per la fase 3 (15 novembre 2026)

Nessuna domanda a Matteo: ogni scelta ha un precedente in GitHub, GitLab, Azure o VS Code.

1. **Accesso**: `PullRequestAccess::for_remote` firma come l'elenco PR e la CI — Bitbucket con
   `forge::bitbucket_api`, gli altri con `get_saved_forge_token` (account di Settings, token di GCM
   senza finestra, variabile d'ambiente del servizio, password del portachiavi) dentro un
   `HostingApi` del servizio giusto (`hosting_kind`: GHE, GitLab SM e Azure Server usano l'API del
   loro server). Il token di `gh auth token`, che la CI di GitHub usa come ultimo ripiego, qui no:
   decisione 2 (solo l'account). Tutto passa da `HostingApi::post_json` / `get_answer`, quindi il
   token arriva a curl sullo standard input.
2. **PR già aperta per quei branch**: si cerca e si restituisce con `already_open`, mai un errore.
   GitHub 422 → `GET pulls?head=owner:branch&base=`; GitLab 409 → `!iid` dal messaggio, se no
   l'elenco per `source_branch`/`target_branch`; Azure 409 (TF401179) → `searchCriteria`; Data
   Center 409 `DuplicatePullRequestException` → `existingPullRequest` dell'errore, se no le PR aperte
   verso il target. **Bitbucket Cloud non documenta** cosa risponde a un secondo POST con gli
   stessi branch (né la documentazione né la community lo dicono): si cerca prima la PR aperta con
   `q=source.branch.name="…" AND destination.branch.name="…"` e si crea solo se non c'è (una GET in
   più; un 403 della ricerca, token senza `read:pullrequest`, non ferma la creazione).
3. **Errori** (`CreatePullRequestError`): `NeedsAccount` (nessun token, 401/203, pagina di login),
   `NoPermission` (403, con lo scope che serve su quel servizio), `BranchNotOnServer`,
   `NothingToPropose` (stesso branch, nessun commit), `Failed`. **Detti prima dell'invio**
   (`known_problem`, che la finestra può chiamare all'apertura): nessun token; su GitLab il token di
   GCM (solo `read_repository write_repository`, mai `api`) e un PAT i cui scope, letti da
   `GET /personal_access_tokens/self` (GitLab 15.5+), non hanno `api`; su un server più vecchio o con
   un token OAuth non si sa e si invia. Prima dell'invio anche: stesso branch nei due lati, titolo
   vuoto, descrizione oltre i 4 000 caratteri su Azure. GitHub, Azure e Bitbucket non dicono gli
   scope di un token senza usarlo (GitHub li manda solo nell'header `X-OAuth-Scopes`, che il nostro
   curl non restituisce): lì il 403 spiega dopo cosa serve.
4. **Bozza**: GitHub `draft`, Azure `isDraft`, Bitbucket Cloud e DC `draft` (DC dalla 8.18; un
   server più vecchio la crea pronta e `CreatedPullRequest::draft` lo dice), GitLab il prefisso
   `Draft:` nel titolo se non ha già `Draft:` / `[Draft]` / `(Draft)`.
5. **Fork**: GitHub `head = owner:branch`; GitLab si crea sul fork (`projects/<fork>/merge_requests`)
   con `target_project_id` letto dal progetto di destinazione; Bitbucket Cloud
   `source.repository.full_name`; DC `fromRef.repository` (anche `~utente/repo`). **Azure da un fork
   no**: serve l'id del fork (`forkSource`), errore che rimanda a *Open on Web* (sezione 6).
6. **Titolo e descrizione** (`propose_pull_request`): un commit → oggetto e corpo; più commit →
   titolo dal nome del branch come GitHub (`-` e `_` diventano spazi, prima lettera maiuscola) e
   descrizione `- oggetto` per commit, dal più vecchio, al massimo 100 righe più "… and N more
   commits"; i merge non contano (come `%{all_commits}` di GitLab), quindi un branch con un commit e
   un merge di `main` è "un commit". L'ordine si costruisce dai parent (prima i genitori, il lato del
   primo parent per primo), non dalle date: uguale da gix e da git. Oltre 1 000 commit (base
   sbagliata) solo il conteggio e il titolo dal branch. 0 commit: `commits == 0`, la finestra lo dice.
7. **Template**: se c'è, **vince sulla descrizione dei commit** (GitHub mette il template nella
   casella anche con un solo commit; l'estensione di VS Code usa il template prima del corpo del
   commit); il titolo resta dal commit o dal branch. Dove si cerca, nel commit della **base** (GitHub,
   GitLab e Azure li leggono dal branch di default): GitHub `.github/`, radice, `docs/`
   (`pull_request_template.md`, maiuscole o minuscole) e le cartelle `PULL_REQUEST_TEMPLATE/` come
   alternative; GitLab `.gitlab/merge_request_templates/*.md` con `Default.md` predefinito e le
   variabili `%{source_branch}`, `%{target_branch}`, `%{first_commit}`, `%{first_multiline_commit}`,
   `%{all_commits}` riempite come GitLab; Azure `.azuredevops/`, `.vsts/`, `docs/`, radice
   (`pull_request_template.md` o `.txt`), con `pull_request_template/branches/<target>.md` che viene
   prima e gli altri file di `pull_request_template/` come alternative. **Bitbucket**: Cloud legge
   `.bitbucket/pull_request_template.md` dal **branch sorgente** (documentazione Atlassian), quindi
   prima `head` poi base; Data Center non ha file (i suoi template di descrizione sono impostazioni
   del server, non lette). Un template oltre 64 KiB si salta. Tutti i template trovati tornano in
   `templates` (il predefinito per primo) per una scelta nella finestra.
8. **Letture in process**: `inproc_state::range_commits` (`git log -z --encoding=UTF-8
   --format=%H%x1f%P%x1f%s%x1f%b <head> ^<base>`) e `inproc_state::tree_entries` (`git ls-tree -z
   --full-tree`, un comando per la radice e uno per le cartelle), i testi con `blob_texts` /
   `cat-file --batch`; con le letture in process spente 4 processi git al massimo. Confronto con
   git in `inproc_vs_cli.rs` (trovate e corrette due differenze: `%b` salta le righe vuote dopo
   l'oggetto; `ls-tree -- sub/` di un submodule elenca il submodule) e impostazione spenta in
   `inproc_setting.rs`; un solo controllo della configurazione per proposta (`config_checks.rs`).
9. **"Va pubblicato prima"**: `branch_publication(root, branch)` dai ref della ricarica
   (`repo::local_branches`, nessuna rete): `NotPublished` (nessun upstream → push `-u`),
   `UpstreamGone`, `Ahead { ahead, behind }` (con `behind` > 0 il push sarà rifiutato finché non si
   fa pull), `Published { behind }` (solo indietro: il server ha già tutto). Restituisce anche
   `remote` e `remote_branch`: la testa della PR è il nome sul server, che può differire da quello
   locale.
10. **Visibile all'utente**: solo il suggerimento degli scope del token di Bitbucket Cloud in
    Settings, che ora nomina `read:pullrequest` e `write:pullrequest` (senza il primo l'elenco delle
    PR di un repository privato della fase 1 fallisce). Riga in `CHANGELOG.md` (*Fixed*) e in
    `USER_GUIDE.md`. Nessun'altra voce: la creazione si vede dalla fase 4.

**Per la fase 4**: sul thread della finestra `PullRequestAccess::for_remote` (remoto della base),
`known_problem` all'apertura (nessun account → *Add Account…*; GitLab senza `api` → spiegato),
`propose_pull_request` e `branch_publication` (*Publish and Create* se `needs_push()`, con la testa
`remote_branch`); `head_repo` quando il remoto del push del branch è un altro repository dello
stesso servizio; scelta tra `templates`; contatore dei 4 000 caratteri su Azure; a PR creata o
`already_open`, link e *Open in Browser*.

### Decisioni prese per la fase 4 (15 novembre 2026)

Nessuna domanda a Matteo: ogni scelta ha un precedente in GitKraken, VS Code o GitHub Desktop.

1. **La finestra sostituisce l'apertura nel browser** nel menu del branch, nel trascinamento e
   nella palette, come in GitKraken (modulo nell'app dal menu e dal trascinamento) e nell'estensione
   di VS Code; *Open on Web* resta dentro la finestra, con gli stessi branch, per chi preferisce la
   pagina del servizio (GitHub Desktop apre solo il browser). Il vecchio secondo passo della palette
   ("in quale branch?") è tolto: la base si sceglie nella finestra.
2. **Dove si apre**: menu di **ogni** branch locale di un repository su un servizio (prima solo dei
   branch pubblicati: ora un branch non pubblicato si pubblica dalla finestra), il trascinamento di
   un branch su un altro (*Create Pull Request ('a' → 'b')…*, con quella base già scelta; una base
   locale diventa il suo branch remoto) e *Git: Create Pull Request…* della palette per il branch
   corrente (il prefisso `Branch:` del piano non esiste tra i `TITLE_PREFIXES`; il titolo resta).
   **Nessun pulsante nella toolbar** né nell'intestazione PULL REQUESTS (il suo unico pulsante è
   Refresh): GitHub Desktop la mette nel menu Branch, GitKraken nel menu del branch.
3. **Base**: tutti i branch remoti dei remoti riconosciuti come servizio, `upstream` per primo
   (flusso dei fork), poi il remoto della testa, poi `origin`; in ognuno `main`/`master`, poi
   `develop`/`dev`, poi in ordine alfabetico. Ricerca con `fuzzy_search`, rifatta solo quando cambia
   il filtro; righe con `show_rows`. Il repository della base è il destinatario; se il remoto della
   testa è un altro repository dello stesso servizio, quello è `head_repo` (fork).
4. **Titolo e descrizione**: dalla proposta della fase 3; una proposta che arriva dopo che l'utente
   ha scritto non sostituisce il testo. Cambiare template sostituisce la descrizione con quel
   template (le variabili di GitLab sono riempite solo nel template predefinito, come le restituisce
   il core).
5. **Publish and Create** (decisione 3 del piano): `NotPublished` → push sul remoto che `git push`
   sceglie (`ops::push_remote`, letto con la proposta) con `-u`; `UpstreamGone` → push sul nome
   dell'upstream con `-u`; `Ahead` → push sull'upstream; **divergente** (`behind > 0` e avanti) →
   nessun push, la finestra dice di fare pull; `Published { behind }` → si crea senza push (il server
   ha già tutto). Il push è `ops::push_branch_to` sulla coda del repository con
   `run_git_action_async` (hook, credenziali, *Cancel* della barra e della finestra); il suo esito
   torna alla finestra (`create_pr_published`), che resta aperta su un errore o un annullamento.
6. **Prerequisiti all'apertura**, con il pulsante che li risolve: nessun account / token senza
   permesso → **Add Account…** (Settings → Cloud & Forge Integrations, la finestra si chiude); Azure
   da un fork; nessun commit da proporre; titolo vuoto; descrizione oltre 4 000 caratteri su Azure
   (contatore accanto a *Draft*). Il pulsante principale resta disabilitato con il motivo nel
   tooltip. *Create* anche con Ctrl+Invio.
7. **Annullamento**: *Cancel* durante il push chiama `cancel_repo_work`; durante la richiesta
   imposta il flag di `HostingApi::with_cancel` (curl si ferma). Chiudere la finestra annulla la
   richiesta in corso; Esc non la chiude mentre qualcosa gira.
8. **A PR creata**: numero e link, **Open in Browser**, stato nella barra, elenco PR della sidebar
   riletto (`load_pull_requests_async`). Già aperta: "A pull request for these branches was already
   open: #N".
9. **Trovato dai test**: un messaggio lungo andava a capo sopra *Add Account…* (ora il pulsante sta
   sotto); nella finestra vera le etichette From/Into/Title/Template erano centrate e *Description*
   a sinistra (ora tutte a sinistra).
10. **Server degli account in memoria (difetto della fase 1, trovato ragionando mentre si cercava un
    test instabile)**: `load_config_checked` sostituiva i server in memoria anche quando non riusciva
    a leggere il file (su Windows una lettura durante il rename di un salvataggio dà un errore di
    condivisione: restavano i valori predefiniti, senza account) e quando un salvataggio era
    avvenuto dopo l'inizio della lettura (rimetteva la versione vecchia). Ora una lettura illeggibile
    non li tocca, e un contatore dei salvataggi sotto lock fa vincere sempre il salvataggio più
    recente. Test `tests/config_forge_hosts.rs` per il primo caso; il secondo non ha un test
    deterministico. Non è la causa del test instabile, che era il server finto: rispondeva 200
    anche alle richieste di git, e il fetch in background con `--prune` cancellava `origin/main`.

### Decisioni prese per la fase 5 (15 novembre 2026)

1. **Cosa fa git con le voci `skip-worktree`** (provato con git 2.56.0.windows.4): non le confronta
   con il disco, modificate o cancellate, come le `assume-unchanged`; gix-status fa lo stesso
   (`index_as_worktree`, flag `SKIP_WORKTREE` / `ASSUME_VALID`). **Eccezione**: in un checkout
   sparse (`core.sparseCheckout=true`, senza `sparse.expectFilesOutsideOfPatterns=true`) git a
   ogni lettura dell'indice toglie il bit ai file `skip-worktree` che trova sul disco e li confronta
   (`clear_skip_worktree_from_present_files`), **senza riscrivere l'indice**: il file resta
   `skip-worktree` finché non lo si toglie o si riapplica il checkout sparse. Con un bit messo a mano
   (`update-index --skip-worktree`, senza checkout sparse) git non lo toglie.
2. **Ripiego che resta**: solo quel caso (`skip_worktree_file_on_disk`, cercato come git: una
   cartella mancante risponde per tutte le voci sotto di lei, quindi in cone mode una prova per
   cartella esclusa, non una per file), l'indice sparse (fase 6) e le voci intent-to-add. Le voci
   `assume-unchanged` ora si leggono in process anche loro (stesso comportamento, provato).
3. **Misure** (`bench_status`, release, questa macchina, nessuna configurazione git dell'utente):
   - checkout sparse, 4 000 di 100 000 file (`bench_repos.py sparse`): **330,6 → 29,9 ms**,
     **2 → 0 processi git** per lo status del refresh (`git status` da solo: 281 ms);
   - indice sparse, stesso repository: 188 ms e 2 processi (ripiego; `git status` da solo 134 ms);
   - checkout completo di 100 000 file, 1 050 modifiche, letto in process: 202 ms, `git status`
     2,6 s. Con `core.fsmonitor=true` e `core.untrackedCache=true` (configurazione di Matteo):
     in process 180 ms, `git status` 189 ms.
   Su un Windows aziendale con antivirus ogni processo git costa da 100 ms a 1 s e ogni stat di
   file è ispezionato: le misure qui sottostimano entrambi i lati (memoria del progetto).
4. **Cosa dicono per le fasi 6 e 7**: la 6 conviene (con l'indice sparse ogni refresh avvia ancora
   2 processi git, 188 ms qui). La 7 secondo la regola della decisione 4 (*farla se in process senza
   fsmonitor è più lento di git con fsmonitor*) qui **non** conviene (180 contro 189 ms), ma la
   lettura in process fa uno stat per ogni file tracciato (100 000), che sotto antivirus pesa più
   del processo di git con fsmonitor: la decisione va a Matteo.
5. **Benchmark nuovo**: `scripts/bench_repos.py sparse <dir> [files] [kept] [sparse_index]` e
   `crates/ctrlgit-core/tests/bench_status.rs` (ignorato; `CTRLGIT_BENCH_REPO`), citati nella skill
   `performance` con il numero di riferimento.

### Decisioni prese per la fase 6 (15 novembre 2026)

1. **Come**: gix non confronta un indice sparse con HEAD (`gix-diff` rifiuta gli indici con voci
   sparse) e gix-status non sa cosa farne sul disco. `expand_sparse_index` costruisce in memoria
   l'indice pieno che git legge (`ensure_full_index`): ogni voce cartella (`Mode::DIR`) diventa i
   file del suo albero, `skip-worktree`, senza stat; le altre voci restano com'erano (stat e flag
   compresi). Poi tutto come senza indice sparse, compreso il controllo dei file
   `skip-worktree` presenti sul disco della fase 5. L'indice su disco non si tocca.
2. **Comportamento di git** (provato con 2.56.0.windows.4): con un indice sparse un file non
   tracciato in una cartella esclusa è elencato (`??`, git espande l'indice e lo dice con un
   *hint*) e un file di una cartella esclusa presente sul disco è confrontato: gli stessi casi
   senza indice sparse, con lo stesso esito. Il test della fase 5 ora gira in tutte e due le
   versioni (`sparse_checkout_status_matches_git`, `sparse_index_status_matches_git`).
3. **Misure** (`bench_status`, 4 000 di 100 000 file, 48 cartelle sparse): **188 → 57,9 ms**,
   **2 → 0 processi git** per lo status del refresh (`git status` da solo: 144 ms). L'espansione
   (96 000 voci da 48 alberi) è il grosso dei 58 ms contro i 30 ms senza indice sparse: accettato,
   resta 2,5 volte più veloce di git senza avviare processi.
4. **Fuori dalla fase**: le altre letture in process (diff) restano a git con un indice sparse
   solo per le voci cartella (`sparse directory entry`), come prima.

### Decisioni prese per la fase 7 (15 novembre 2026)

1. **Niente soglia fissa, una scelta misurata** (cambia la decisione 4, che diceva "repository
   grande"): CtrlGit lancia `git status` senza lock opzionali (`GIT_OPTIONAL_LOCKS=0`, per non
   disturbare gli altri programmi), quindi git non salva nell'indice il token del daemon. Dopo che
   il daemon riparte (un riavvio) git rifà la scansione completa a ogni refresh finché qualcosa non
   riscrive l'indice: una soglia avrebbe dato 2–4 s a refresh invece di 0,3 s. In più nessuna
   soglia sa quanto pesa l'antivirus del PC. `status_choice::Chooser` misura una volta ciascuna
   lettura (prima in process), poi usa la più veloce e rimisura l'altra ogni `PROBE_EVERY` = 20
   letture; i tempi sono medie (un quarto alla nuova misura), così una lettura lenta non cambia la
   scelta; 32 repository ricordati, il meno recente dimenticato. Senza fsmonitor nessuna misura e
   sempre in process, come prima.
2. **fsmonitor acceso**: `core.fsmonitor` vero o un hook (ogni valore che git non legge come
   falso), come `RepoHealth::fsmonitor_on`.
3. **Un processo, non due**: quando legge git, `status.showUntrackedFiles` si legge in process
   (`inproc::config_string`), non con `git config --get`. Con le letture spente resta git.
4. **Misure** (`bench_status` sul checkout completo di 100 000 file, 1 050 modifiche, con le
   sessioni dei filoni che compilavano: numeri più alti di quelli della fase 5):
   - senza fsmonitor: in process 445 ms, `git status` 4,6 s → in process, 0 processi;
   - fsmonitor col daemon attivo: in process 364 ms, `git status` 2,1 s → in process, git solo per
     la prova (0,1 processi a refresh);
   - daemon fermo: in process 291 ms, `git status` 4,3 s → in process.
   Su questo PC git con fsmonitor non vince; sul PC aziendale, se vince, viene scelto.
5. **Test**: `crates/ctrlgit-core/tests/status_choice.rs` (binario suo: il registro dei comandi e
   i tempi sono globali). `core.fsmonitor` punta a un hook che non esiste: git conta il monitor come
   acceso, dice che non può eseguire l'hook e scandisce tutto, quindi nessun daemon parte nei test.
   Unit test della scelta in `git/status_choice.rs`.

### Decisioni prese per la fase 8 (15 novembre 2026)

1. **Finestra vera** (`run-app`, copia dell'eseguibile nello scratchpad, `CTRLGIT_CONFIG_DIR`
   di prova; la configurazione reale di Matteo ha lo stesso hash prima e dopo):
   - checkout sparse da 100 000 file con indice sparse: *Changes 42* (40 modificati, 2 non
     tracciati), come `git status`; *Git Console (2)* dall'apertura, nessuno status con git;
   - remoto Data Center (`https://127.0.0.1:9/scm/DEMO/demo-repo.git`): PULL REQUESTS dice
     prima che manca l'account per 127.0.0.1 con **Add Account…**, poi l'errore di connessione
     con **Retry**; il menu del branch ha *Create Pull Request…*; la finestra dice che il branch
     non è pubblicato (*Publish and Create* con `-u`) e che non c'è una base, e il pulsante
     principale è disabilitato con il motivo nel tooltip.
   - Trovato: il pulsante disabilitato si vede quasi come quello attivo, e prima della base
     l'etichetta resta *Create Pull Request*. Messo in roadmap (sezione 1, "Pull request e CI").
2. **`verify`**: l'ultimo è quello della fase 7 (`ea5e9a1`): 1419 passati, 0 falliti, 13
   ignorati; la fase 8 cambia solo documenti.
3. **Account reali**: nessuno disponibile; le prove vere sono nella sezione 2 della roadmap.
4. **Punti aperti spostati in roadmap**: tutti quelli della sezione 6 non chiusi (client
   fsmonitor in process, fork su Azure e su altri host, scope GitHub, DC via SSH senza account,
   build esterne, verifiche con account veri), più i due test che cedono sotto carico.

5. **Suite Linux su omarchy** (a `b94be6d`, dopo il push): tre fallimenti, corretti dalla
   sessione Linux e portati su `main` in `46eaa0b`, poi 1439 passati, 0 falliti, 13 ignorati, fmt e
   clippy puliti:
   - **bug vero**: un clic fuori da un dialogo arrivava alla finestra dietro (con *Create Branch*
     aperto, *Stash* nella toolbar faceva lo stash); il modal layer di egui ferma solo la
     tastiera. Lo sfondo del dialogo ora prende i clic, come `egui::Modal`. Su Windows il test
     passava: non si sa perché, il codice è lo stesso;
   - due test fragili: il cassetto del terminale che sale (solo Unix) e la risposta di Git
     Credential Manager che sposta i pulsanti.

## 6. Punti aperti

- I token di Git Credential Manager: su GitHub (`repo`) bastano per creare una PR; su GitLab no
  (solo `read_repository write_repository`, serve un PAT con `api`); su Bitbucket Cloud non è
  verificato che lo scope del consumer di GCM comprenda `pullrequest:write`. La fase 3 lo dice
  all'utente prima dell'invio, non dopo l'errore. (Fase 3: fatto per GitLab, GCM e PAT senza
  `api`; per Bitbucket Cloud lo scope di GCM resta da verificare e il 403 lo spiega dopo.)
- Bitbucket non è mai stato provato con un account reale (roadmap, sezione 2): le fasi 1–4 si
  fanno su server finti; la prova vera va in fase 8 se c'è un account, altrimenti resta in
  roadmap.
- (fase 1, chiuso in fase 2) L'hash di 12 caratteri delle PR di Cloud: completato dal repository
  (decisione 7 della fase 2).
- (fase 1) Un remoto Data Center via SSH **senza** account (`ssh://git@host:7999/…`): l'API si
  cerca su `https://host`, senza porta né path del server, che dall'URL SSH non si sanno. Con
  l'account del server è giusto; senza, l'errore dice di aggiungerlo.
- (fase 1) Non verificato con un account reale che lo scope del consumer OAuth di GCM su Bitbucket
  Cloud comprenda `pullrequest` in lettura (serve per l'elenco con *Sign in with browser*).
- (fase 2) Non verificato con un account reale: che `GET /commit/{hash}/statuses` di Bitbucket
  Cloud accetti l'hash di 12 caratteri (serve solo per una PR il cui commit non è nel repository);
  che lo scope del consumer OAuth di GCM legga gli statuses; che il limite senza token di Cloud sia
  60 richieste l'ora (dalla documentazione).
- (fase 2) Data Center: se una versione futura toglie `/rest/build-status/1.0`, il ripiego su
  `/commits/{sha}/builds` dà tutte le build solo se quella versione le elenca senza `key`
  (BSERV-19724). Da provare su un server vero in fase 8.
- (fase 3) Bitbucket Cloud: non verificato cosa risponde a un secondo POST con gli stessi branch
  (per questo si cerca prima la PR aperta), né che lo scope del consumer OAuth di GCM comprenda
  `pullrequest:write` (se manca, il 403 lo dice dopo l'invio).
- (fase 3) Testi d'errore non verificati su server veri, presi dalla documentazione e dai forum:
  GitLab per un branch che non c'è (`Source branch "x" does not exist`), Data Center
  (`NoSuchBranchException`, `existingPullRequest` dentro l'errore 409, `draft` ignorato prima della
  8.18), Azure (TF401179, TF401398). Un testo diverso finisce in `Failed` con il messaggio del
  server, non in un errore sbagliato.
- (fase 3) Azure DevOps: PR da un fork non create (serve `forkSource` con l'id del repository);
  template per branch con `/` nel nome (`release/1.0`) non riconosciuti; `api-version=6.0`, come
  elenco PR e CI, esclude Azure DevOps Server 2019.
- (fase 4) Non provata con un account vero: la creazione è verificata solo contro server finti (e2e
  con GitHub Enterprise e GitLab finti, push su un repository bare locale). Da fare in fase 8 se c'è
  un account di prova.
- (fase 4) Nessuna scelta del remoto di destinazione oltre alla lista delle basi (che comprende
  tutti i remoti); un fork su un altro servizio o host del remoto della testa non è proposto come
  `head_repo` (resta vuoto: la PR punterebbe a un branch dello stesso repository).
- (fase 4) Il push di *Publish and Create* rifiutato non apre *Push Rejected* (che è per il branch
  corrente): la finestra dice di fare pull.
- (fase 3) GitHub: gli scope di un token classico si saprebbero prima dell'invio dall'header
  `X-OAuth-Scopes`, che `curl_request` non restituisce (servirebbe `%header{}` di curl 7.84+).
- (fase 2) Un DC con molte build esterne: il segno apre la pagina del commit su Bitbucket, mai
  Jenkins o Bamboo (la stessa regola degli altri servizi). Se Matteo vuole aprire la build esterna,
  è una scelta da fare per tutti i servizi insieme (con un'impostazione o una conferma).
