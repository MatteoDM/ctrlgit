# Piano: Clone per provider, gestione SSH, Init (stile GitKraken)

Stato: **approvato** (accesso OAuth: opzione A, Git Credential Manager). Una fase = un commit su `main`, fatto solo quando l'utente lo chiede.

| Fase | Stato |
|------|-------|
| 1 | fatta: account degli 8 provider, Settings → Integrations |
| 2 | fatta: namespace e repository degli 8 provider (core) |
| 3 | fatta: accesso dal browser con Git Credential Manager (GitHub.com, Bitbucket.org, Azure DevOps) |
| 4 | fatta: finestra Repository Management, scheda Clone per provider (UI) |
| 5 | fatta: modalità SSH e `GIT_SSH_COMMAND`, chiavi ed25519, known_hosts, caricamento chiave via API (core) |
| 6 | fatta: pagina Settings → SSH e pulsanti "Add SSH Key" / "Generate SSH Key…" negli account (UI) |
| 7 | fatta: scheda Init (template inclusi nel binario, creazione sul servizio, push `-u`) |
| 8 | da fare |

## 1. Cosa fanno gli altri client (ricerca, novembre 2026)

### GitKraken Desktop
- **Repository Management** (Alt+O) con tre schede: *Open*, *Clone*, *Init*.
- **Clone**: a sinistra *Clone with URL* più un pannello per ogni integrazione (GitHub.com, GitHub
  Enterprise, GitLab.com, GitLab Self-Managed, Bitbucket.org, Bitbucket Server/DC, Azure DevOps).
  A destra cartella di destinazione con Browse e un menu "Repository to clone" con ricerca, a gruppi
  (su Azure DevOps per progetto). Opzioni avanzate: shallow clone (branch, depth, since date),
  sparse checkout, flag personalizzati. Il repository si apre a clone finito.
- **Autenticazione**: i cloud via OAuth che passa da gitkraken.dev (serve l'account GitKraken, cioè
  un loro backend); in alternativa PAT. I self-hosted (GHE, GitLab SM, Bitbucket DC) solo PAT con
  *host domain* e link "Generate a token on …". Azure DevOps: host `dev.azure.com/<org>`, PAT con
  scope *Code (Read)* per la lettura; OAuth richiede che l'organizzazione permetta le app di terze
  parti. Un account per provider per profilo.
- **Preferences → SSH**: *Use local SSH agent* (su Windows solo Pageant), chiave privata e pubblica
  con Browse, *Generate* (crea la coppia e la usa), copia della pubblica, *Use default Git
  Credential Manager* (dalla 10.0), *strict host key checking* (dalla 9.6). Non legge gli alias di
  `~/.ssh/config`.
- **Per integrazione** (Preferences → Integrations): "Generate SSH key and add to <provider>" e
  "Add key to <provider>" via API (GitHub, GHE, GitLab, Bitbucket); per Azure DevOps solo
  "Generate SSH key and copy to clipboard" (Azure non ha un'API pubblica per le chiavi SSH).
- **Init**: percorso, nome, `.gitignore` da template, licenza, README; "local" oppure creazione del
  repository sul provider (GitHub, GitLab, Bitbucket, Azure DevOps) con remoto già collegato.

### Gli altri
- **GitHub Desktop**: solo GitHub/GHE; login nel browser (OAuth con ritorno all'app), lista "Your
  repositories" raggruppata per proprietario, nessuna gestione SSH (usa il sistema).
- **Tower**: "Services" con account GitHub/GitLab/Bitbucket/Azure (OAuth o token), clone dalla lista
  dell'account, gestione delle chiavi pubbliche per account (scheda *Public Keys*: genera e carica),
  chiave privata per singolo remoto.
- **Fork**: account GitHub/GitLab/Bitbucket/Azure in Preferences → Accounts, clone dalla lista;
  generazione chiave SSH nelle preferenze; usa il Git di sistema.
- **Sublime Merge**: nessun account; clone da URL; usa ssh/credential helper di sistema.

### Vincoli tecnici scoperti
- **OAuth senza backend** richiede un'app registrata dal progetto presso ogni provider:
  - GitHub: *device flow* con solo `client_id` (nessun segreto) → `github.com/login/device/code`.
  - GitLab: *Device Authorization Grant* da GitLab 17.1 (applicazione *non confidential*).
  - Bitbucket Cloud: OAuth con consumer key **e segreto**; le *app password* sono state disattivate
    il 9 giugno 2026, ora ci sono gli **API token** (REST: Basic `email:token`; git:
    utente `x-bitbucket-api-token-auth` o lo username).
  - Azure DevOps: l'OAuth "Azure DevOps" non accetta nuove app da aprile 2025 e chiude nel 2026;
    va usato **Microsoft Entra ID** (risorsa `499b84ac-1321-427f-aa17-267ca6975798`), che nei tenant
    aziendali spesso chiede il consenso di un amministratore per un'app multi-tenant non verificata.
- **Git Credential Manager** (2.9.1 già installato con Git for Windows su questa macchina) ha app
  OAuth già registrate e accettate: `git credential fill` per `github.com`, `bitbucket.org`,
  `dev.azure.com` apre il login nel browser e restituisce un token valido anche per le REST API
  (Azure: token Entra, `credential.azreposCredentialType=oauth`). **Limite**: su GitLab i token di
  GCM hanno solo `read_repository write_repository`, che **non** bastano per le API (serve
  `read_api`); su GitHub gli scope sono `repo gist workflow`, quindi niente `write:public_key`
  (il caricamento della chiave SSH ricade su "copia e apri la pagina").
- **Azure DevOps Server**: base `https://server[/tfs]`, poi la *collection*
  (`DefaultCollection` di solito), poi progetto. Versioni API: TFS 2015 → 2.0, 2017 → 3.0,
  2018 → 4.0, ADS 2019 → 5.0, 2020 → 6.0, 2022/ADS → 7.x. Un server più vecchio risponde 400
  "*The requested REST API version of X is out of range … latest … is Y*": si legge Y da lì.
  Collezioni: `GET {base}/_apis/projectCollections` (può essere vietato a un utente normale →
  campo manuale). PAT in Basic `:<pat>`. Molti server aziendali usano anche l'autenticazione
  Windows (NTLM/Kerberos), che curl fa con `--negotiate -u :`.

## 2. Architettura proposta

- **Core, nuovo modulo `hosting/`** (accanto a `forge.rs`, che resta per le PR):
  - `HostingKind`: `GitHub`, `GitHubEnterprise`, `GitLab`, `GitLabSelfManaged`, `Bitbucket`,
    `BitbucketDataCenter`, `AzureDevOps`, `AzureDevOpsServer`.
  - `HostingAccount` in `config.json` (host, utente, metodo di accesso, collection e versione API
    per Azure Server, protocollo preferito HTTPS/SSH); **segreti solo nel keychain** tramite
    `secrets.rs` (chiave `forge:<host>`, come oggi). Migrazione automatica degli account attuali
    di Settings → Integrations (`github`, `gitlab`, `azure_devops`, `custom_hosts`).
  - Un trait `Http` (impl. con il `curl_request` esistente: token su stdin, mai in riga di comando,
    certificato sempre verificato); i test usano il server finto su `127.0.0.1` già presente in
    `forge.rs`, spostato in un modulo di test condiviso. Paginazione a numero di pagina
    (GitHub `per_page/page`, GitLab `page`, Bitbucket `next` nel corpo, Bitbucket DC
    `nextPageStart`, Azure `$top/$skip`).
  - Operazioni per provider: `whoami`, `namespaces` (org/utente; gruppi e sottogruppi; workspace →
    progetti; collection → progetto), `repositories(namespace)` con URL HTTPS e SSH,
    `create_repository`, `add_ssh_key`. Tutto su thread in background, risultati in cache per
    account con limite e invalidazione su "Aggiorna".
- **UI**: il dialogo Clone diventa la finestra **Repository Management** con schede
  *Open / Clone / Init* (stessi tasti di oggi). Liste virtualizzate (migliaia di repository),
  ricerca fuzzy (`fuzzy.rs`), nessuna chiamata di rete o al disco nel frame.
- **SSH**: impostazioni nuove in `AppConfig` (`ssh.mode` = *Sistema* | *Agent locale* |
  *Chiave di CtrlGit*, percorsi chiave, host key checking) applicate a ogni git che CtrlGit avvia
  con `GIT_SSH_COMMAND` (in `git/exec.rs`, accanto ad askpass). In modalità *Sistema* non si tocca
  nulla (`core.sshCommand` e `~/.ssh/config` dell'utente restano validi). Su Windows *Agent locale*
  usa `C:\Windows\System32\OpenSSH\ssh.exe`, l'unico che parla con il servizio ssh-agent di Windows
  (l'ssh di Git for Windows non lo vede); Pageant via la sua named pipe OpenSSH.
- **Generazione chiavi** in-process con il crate `ssh-key` (RustCrypto, MIT/Apache) e funzioni
  `ed25519` + `encryption`: niente passphrase sulla riga di comando di `ssh-keygen` (visibile a
  chiunque sulla macchina), nessun processo, file con permessi `0600` / ACL solo utente.
- **Init**: `git init -b <branch>` (fallback `symbolic-ref` per git < 2.28), file scritti da
  CtrlGit, commit iniziale facoltativo, `remote add`, eventuale creazione sul provider e `push -u`.
  Template `.gitignore` (da github/gitignore, CC0) e licenze (da choosealicense.com, MIT) **inclusi
  nel binario**: funzionano offline e dietro proxy aziendali.

## 3. Fasi (un commit ciascuna)

| # | Fase | Contenuto | Test |
|---|------|-----------|------|
| 1 | **Account dei provider (core)** | `hosting/` con gli 8 tipi, modello account, migrazione da `integrations`, segreti nel keychain, `HostingApi` su curl, verifica PAT per tutti gli 8 (`whoami`), Azure Server: collection + rilevamento versione API | server HTTP finto, migrazione config, nessun segreto in `config.json` |
| 2 | **Navigazione e lista repository (core)** | namespace e repository per ogni provider con paginazione, URL HTTPS/SSH (la cache con limite va con la finestra, fase 4: è lei che la libera alla chiusura) | risposte JSON finte per ogni provider, paginazione, errori 401/403/404/HTML |
| 3 | **Accesso dal browser (core)** | secondo la decisione A/B/C sotto | token finti, `git credential` finto |
| 4 | **Finestra Repository Management: Clone (UI)** | schede, lista provider a sinistra, connessione (OAuth/PAT + URL server), albero namespace, lista con ricerca, HTTPS/SSH, Browse, opzioni attuali (submodule, progresso, annulla); Settings → Integrations riusa gli stessi form | e2e headless: navigazione, ricerca, avvio clone su repository locale "remoto" |
| 5 | **SSH (core)** | modalità SSH e `GIT_SSH_COMMAND`, generazione ed25519 con passphrase, validazione coppia e impronta, `known_hosts` (lista, rimozione, strict checking), caricamento chiave via API (GitHub/GHE, GitLab, Bitbucket, Bitbucket DC; Azure: copia + apre `/_usersSettings/keys`) | chiave generata letta da `ssh-keygen -y`, env dei git avviati, server finto per l'upload |
| 6 | **SSH (UI)** | pagina *Settings → SSH* come quella di GitKraken + pulsanti "Genera e aggiungi a <provider>" negli account | e2e headless della pagina |
| 7 | **Init (core + UI)** | scheda Init: cartella + Browse, nome, branch iniziale (default `init.defaultBranch`), `.gitignore` multi-template con ricerca, licenza, README, commit iniziale, remoto, "crea anche su <provider>" (namespace, privato/pubblico) e push | repository temporanei, server finto per la creazione, e2e |
| 8 | **Chiusura** | prova nella finestra vera (`run-app`), `verify` completo, Linux in Docker, rilettura documenti | tutta la suite |

Ogni fase aggiorna `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md` e `CHANGELOG.md`
(`[Unreleased]`) per la parte che tocca e passa `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets --locked -- -D warnings` e
`cargo test --workspace --locked --no-fail-fast`.

## 4. Decisioni per l'utente

1. **Accesso OAuth ai cloud** (il nodo principale):
   - **A — Git Credential Manager** (consigliata): "Accedi con il browser" chiede il token a GCM,
     che ha già app OAuth approvate. Zero registrazioni, funziona subito nei tenant aziendali.
     Copre GitHub.com, Bitbucket.org, Azure DevOps; per GitLab.com serve comunque un PAT (o `glab`
     già autenticato), perché i token di GCM non bastano per le API. Su Linux/macOS dove GCM manca
     resta il PAT (e `gh auth token` / `az account get-access-token` se presenti).
   - **B — App OAuth di CtrlGit**: device flow GitHub e GitLab, Entra device code per Azure, OAuth
     Bitbucket con segreto nel binario. Serve che tu registri 4 app e ne inserisca i client id; su
     Azure molti tenant bloccano le app non verificate.
   - **C — Entrambe**: A subito, B in una fase successiva per GitHub e GitLab (device flow).
2. **Template `.gitignore` e licenze**: inclusi nel binario (consigliato, offline) o scaricati
   dall'API di GitHub.
3. **Ordine**: le fasi come sopra (Clone → SSH → Init) o Init prima, perché è la più piccola e
   indipendente.

## 5. Decisioni prese per le fasi 5 e 6 (11 novembre 2026)

- **Opzione Git Credential Manager tolta**: CtrlGit è già l'ultimo `credential.helper` dopo
  quelli dell'utente, quindi GCM risponde già per HTTPS.
- **Azure DevOps e ed25519**: si genera sempre ed25519; per Azure la UI mostra
  `hosting::ssh_key_note` (Azure accetta da tempo solo RSA: se rifiuta, usare una chiave RSA
  esistente). Nessun crate `rsa` (avviso RUSTSEC-2023-0071).
- **Pageant**: più avanti; *Agent locale* su Windows usa solo il servizio ssh-agent di Windows.
- **Chiave generata**: `~/.ssh/ctrlgit_ed25519`, mai sovrascritta.
- **Prove con account reali**: nessuna in fase 5 (solo server finto); la prova vera è nella fase 8.
- **`ssh-key` 0.7.0-rc.12** fissata: la 0.6 stabile usa sha2 0.10 / aes 0.8, che si sarebbero
  compilati accanto a sha2 0.11 / aes 0.9 già nel lockfile. Le altre dipendenze nuove
  (ed25519-dalek 3, curve25519-dalek 5, bcrypt-pbkdf 0.11, hmac 0.13, sha1 0.11) sono stabili.

## 6. Decisioni prese per la fase 7 (12 novembre 2026)

- **Template inclusi nel binario** (decisione 2 della sezione 4, come dice l'architettura): tutti
  i `.gitignore` di github/gitignore (radice e `Global/`, CC0) e le 47 licenze di
  choosealicense.com (MIT), circa 600 KB, importati da `scripts/update_templates.py`; la nota
  delle licenze è in fondo a `packaging/about.hbs`.
- **Primo commit**: solo i file scritti da CtrlGit; ciò che la cartella aveva resta non tracciato.
  Nessun file già presente viene sovrascritto.
- **Ordine**: prima il controllo della cartella e del branch, poi la creazione sul servizio, poi
  il repository locale: un nome già preso non lascia nulla in locale. Un errore dopo `git init`
  (es. il push) apre comunque il repository e mostra l'errore.
- **Branch iniziale**: `init.defaultBranch`, altrimenti `main` (non il `master` di git).
