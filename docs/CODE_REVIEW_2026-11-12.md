# Seconda code review completa (2026-11-12)

Review di tutta l'app sul commit `7d6e648` (v0.18.0 + 3 commit). Stesso metodo, stesse gravità
e stessi stati di verifica di `PIANO_CODE_REVIEW.md` e `CODE_REVIEW_2026-11.md`.

## Perché

La review precedente si è chiusa il 10 novembre sul codice di v0.14.0. Dopo sono arrivati 21
commit e tre release (v0.16–v0.18), con circa 20.000 righe di Rust in 92 file, mai rivisti:
account di otto servizi di hosting, token dati a git, login nel browser con Git Credential
Manager, chiavi SSH, `known_hosts`, passphrase ricordate, finestra Repository Management (Clone,
Init), conferma prima di mandare all'AI ciò che sembra un segreto. È il codice più delicato
dell'app, per questo la sicurezza viene per prima.

## Fasi e stato

| Fase | Stato |
| :--- | :--- |
| 0. Baseline automatica | fatta: nessun problema (sotto) |
| 1. Sicurezza | fatta e corretta: 2 punti alti, 2 medi, 2 bassi, tutti corretti |
| 2. Concorrenza e ciclo di vita | fatta e corretta: 1 punto medio, 3 bassi, tutti corretti |
| 3. Robustezza e panic | fatta e corretta: 1 punto medio, 1 basso, tutti corretti |
| 4. Correttezza del core | fatta e corretta: 1 punto medio, 1 basso, tutti corretti |
| 5. Layer UI | fatta e corretta: 2 punti medi, 1 basso, tutti corretti |
| 6. Prestazioni | fatta e corretta: 1 punto medio, 1 basso (entrambi introdotti da correzioni di questa review), tutti corretti; benchmark invariati |
| 7. Piattaforme | fatta e corretta: 1 punto medio, 2 bassi, tutti corretti; Linux in Docker e clippy macOS (sotto) |
| 8. Test | fatta: 3 punti bassi (1 test instabile, 2 lacune), corretti; copertura 87,9% |
| 9. Manutenibilità | fatta e corretta: 4 punti bassi, tutti corretti |

## Richieste da fare a fine review

- **Changes, tasto destro su una cartella** (Unstaged e Staged, vista ad albero): *Stage Folder*
  e *Discard Changes in Folder* per le modifiche non in stage, *Unstage Folder* per quelle in
  stage. Valgono per tutti i file sotto la cartella, sottocartelle comprese a qualunque
  profondità, con un solo comando git per azione (a lotti, come lo stage di molti file), e Discard
  con la conferma delle azioni distruttive. Richiesta dell'utente del 2026-11-13.
- **File di testo aperti in Hex Diff** (es. `doxy.conf.template`). Richiesta dell'utente del
  2026-11-13. Causa trovata: `hex_diff::is_binary_diff_text` considera binario un diff che
  contiene `" differ\n"` in un punto qualsiasi, anche nel contenuto (serviva per la riga di git
  `Binary files a/x and b/x differ`); ogni Doxyfile ha nei commenti "…whose names only differ"
  a fine riga. Stesso rischio per `GIT binary patch` nel testo. Da controllare anche che il
  toggle Hex (`hex_diff_override`) non resti attivo passando a un altro file.

## 0. Baseline automatica

Su Windows, al commit `7d6e648`:

- `cargo fmt --all --check`: pulito.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: nessun avviso; anche per
  `aarch64-apple-darwin` (`ctrlgit-core` e `ctrlgit-ui`).
- `cargo deny check`: advisories, bans, licenses e sources ok; solo duplicati di versione già
  noti (crate di `egui`/`winit`/`windows-sys`).
- `cargo test --workspace --locked --no-fail-fast`: tutti verdi (UI 574 passati e 7 ignorati,
  core 348 passati e 1 ignorato, più i test di integrazione), in 7 minuti e 30 secondi.

## 1. Sicurezza

### Riepilogo

| # | Gravità | Stato | Punto | Esito |
| :--- | :--- | :--- | :--- | :--- |
| 1.1 | Alto | Verificato sul codice | La passphrase ricordata di una chiave SSH va a domande che non sono quella di ssh | **Corretto** |
| 1.2 | Alto | Verificato sul codice (test) | Il controllo di fiducia non guarda le submodule | **Corretto** |
| 1.3 | Medio | Verificato sul codice | Estensioni Git LFS e hook "di Git LFS" eseguono comandi senza chiedere | **Corretto** |
| 1.4 | Medio | Verificato sul codice (test) | Togliere un host da `known_hosts` toglie anche le revoche | **Corretto** |
| 1.5 | Basso | Verificato sul codice | Altri comandi della config del repository non contati | **Corretto** |
| 1.6 | Basso | Verificato sul codice | Un URL con le credenziali dentro si vede nella Git Console | **Corretto** |

Il resto del codice nuovo regge: i token vanno a curl sullo stdin (mai sulla riga di comando),
il certificato è sempre controllato, un redirect non porta un token da https a http, `next` di
Bitbucket è seguito solo sulla stessa API, `PRIVATE-TOKEN` non segue redirect, i token degli
account vanno a git solo per l'host e il protocollo esatti, `Debug` non stampa mai un token, le
chiavi generate sono `0600` (ACL del solo utente su Windows), GCM gira con `-c
credential.helper=` davanti, `git clone` ha `--` prima dell'URL.

### 1.1 La passphrase ricordata di una chiave SSH va a domande che non sono quella di ssh

**Dove**: `crates/ctrlgit-core/src/askpass.rs`, `classify` e `serve`.

**Cosa succede**: una domanda è considerata "passphrase di una chiave" se contiene la parola
*passphrase*, e la chiave è il primo testo fra apici. Se per quella chiave c'è una passphrase
ricordata (*session* o *keychain*), `serve` la risponde subito, senza dialogo; con il token del
fetch in background, che non mette `BatchMode`, anche senza che l'utente faccia nulla. Due testi
che non vengono da ssh arrivano così ad askpass:

- un prompt *keyboard-interactive* scritto dal server SSH. ssh dalla 8.4 lo mostra preceduto da
  `(user@host) `, le versioni precedenti così come il server lo scrive (OpenSSH di Windows 10:
  8.1). Il server chiede `Enter passphrase for key '~/.ssh/id_ed25519': ` e riceve la passphrase;
- la domanda della password di ssh, `<user>@<host>'s password: `, quando il nome utente viene
  dall'URL di un remote (una submodule di un repository clonato, un URL incollato):
  `Enter passphrase for key '~/.ssh/id_ed25519'@evil.example's password: ` conteneva
  *passphrase* ed era controllata prima della forma `'s password:`.

`~/` nel percorso basta: l'attaccante non deve conoscere la home dell'utente.

**Correzione**: la chiave si legge solo dalla forma esatta della domanda di ssh,
`Enter passphrase for key '<path>': ` dall'inizio alla fine (`passphrase_key`); qualunque altro
testo resta una domanda di passphrase mostrata nel dialogo, senza chiave a cui una passphrase
ricordata possa rispondere. La forma `'s password:` è controllata prima. Resta il caso del primo
punto con ssh più vecchio della 8.4, che non distingue il prompt del server da quello proprio.

**Test**: `askpass::tests::only_ssh_s_own_question_names_a_key_whose_passphrase_may_be_given`.

### 1.2 Il controllo di fiducia non guarda le submodule

**Dove**: `crates/ctrlgit-core/src/trust.rs`, `commands_run_by`;
`crates/ctrlgit-core/src/git/parse.rs`, `detect_submodules_with_status`.

**Cosa succede**: all'apertura `commands_run_by` legge la config locale e gli hook del solo
repository aperto. Però a ogni refresh, per una submodule spostata dal commit registrato,
CtrlGit esegue `git -C <submodule> status`, che usa la config della submodule
(`.git/modules/<nome>/config`: `core.fsmonitor`, i filtri) e ne esegue gli hook
(`post-index-change`). Un archivio scaricato con una submodule così si apriva senza domanda ed
eseguiva il comando.

**Riproduzione**: `tests/repo_trust.rs`, `the_settings_and_hooks_of_submodules_count_too`
(`core.fsmonitor` e un hook nella submodule: prima della correzione la lista era vuota).

**Correzione**: `commands_run_by` scende nelle submodule estratte elencate da `.gitmodules` (a
qualunque profondità, fino a 8 livelli, solo percorsi interni al working tree), con la loro
config e i loro hook, e li mostra come `submodule <path>: <chiave>`. Le submodule si leggono 8
alla volta, perché è il thread della UI ad aprire il repository; una che non si riesce a leggere
fa chiedere la fiducia.

### 1.3 Estensioni Git LFS e hook "di Git LFS" eseguono comandi senza chiedere

**Dove**: `crates/ctrlgit-core/src/trust.rs`, `runs_a_command` e `is_lfs_hook`.

**Cosa succede**:

- I filtri di Git LFS scritti da `git lfs install` non contano, giustamente. Però Git LFS esegue a
  sua volta `lfs.extension.<nome>.clean`/`smudge` dentro il filtro, quindi anche durante
  `git status` sui file che git rilegge (in un archivio, tutti). Allo stesso modo esegue
  `lfs.customtransfer.<nome>.path` durante i download. Nessuna di queste chiavi era contata.
- Un hook era considerato "di Git LFS" se ogni riga era un commento, `git lfs …` con al massimo
  4 parole, oppure **una riga qualsiasi che inizia con `command -v git-lfs `**. Così
  `command -v git-lfs >/dev/null 2>&1 || true; touch /tmp/pwned` passava, anche in un hook
  `post-index-change`, che git esegue a ogni refresh dell'indice.

**Correzione**: `lfs.<sottosezione>.clean`/`smudge`/`path` contano. Un hook è di Git LFS solo
se si chiama `pre-push`, `post-checkout`, `post-commit` o `post-merge`, se la sua riga è
esattamente `git lfs <nome> "$@"` e se il controllo è esattamente quello che scrive Git LFS 2
(`echo`) o 3 (`printf`), con un messaggio che non contiene `$`, `` ` `` o `"`.

**Test**: `trust::tests::a_command_hidden_in_a_git_lfs_hook_makes_it_a_hook_of_its_own`,
`trust::tests::git_lfs_extensions_transfer_agents_and_tool_paths_run_commands`.

### 1.4 Togliere un host da `known_hosts` toglie anche le revoche

**Dove**: `crates/ctrlgit-core/src/ssh/known_hosts.rs`, `remove_host` e `knows`.

**Cosa succede**: *Settings → SSH* → *Remove* toglieva ogni riga che nomina l'host, comprese
`@revoked` e `@cert-authority`. `ssh-keygen -R` invece le conserva. Togliere un host (il
rimedio abituale a "la chiave dell'host è cambiata") cancellava quindi anche la revoca di una
chiave, e con *Ask* o *Trust new hosts* quella chiave poteva tornare accettata. `knows` contava
una riga `@revoked` come host conosciuto.

**Correzione**: le righe con un marcatore restano e non contano come host conosciuto.

**Test**: `ssh::known_hosts::tests::a_revoked_key_and_a_certificate_authority_stay_when_their_host_goes`.

### 1.5 Altri comandi della config del repository non contati

**Dove**: `crates/ctrlgit-core/src/trust.rs`, `runs_a_command`.

**Cosa succede**: tre chiavi eseguono un programma quando l'utente fa un'azione, non
all'apertura: `gpg.ssh.defaultKeyCommand` (commit firmato con SSH senza `user.signingKey`) e
`mergetool.<tool>.path` / `difftool.<tool>.path`, che sostituiscono il programma del tool scelto
dall'utente nella sua config globale. Tutte le altre chiavi di questo tipo (`.cmd`,
`gpg.program`) erano già contate.

**Correzione**: anche queste contano (stesso test di 1.3).

### 1.6 Un URL con le credenziali dentro si vede nella Git Console

**Dove**: `crates/ctrlgit-core/src/git/exec.rs`, `log_git_command`; `ops/clone.rs`.

**Cosa succede**: la console registra la riga di comando così com'è. Un URL incollato come
`https://user:token@host/repo` compare in chiaro nella console, che si vede a schermo durante
una condivisione. È solo in memoria, non va su disco né nel crash log. Git lo salva comunque
nella `.git/config` del clone.

**Correzione**: la console mostra `https://user:***@host` per ogni argomento che è un URL con
una password (`without_url_password`, in `log_git_command`: vale per tutti i comandi). La
`.git/config` resta come la scrive git.

**Test**: `git::exec::tests::a_password_in_a_url_is_not_shown_in_the_console`.

## 2. Concorrenza e ciclo di vita

Codice guardato: i thread e i lock arrivati dopo `6af7fe6` (`hosting/gcm.rs`, `ssh/passphrase.rs`,
`askpass.rs`, `account_credentials.rs`, `secrets.rs`, `modals/hosting_browser.rs`,
`modals/init_repo.rs`, `modals/clone_repo.rs`, `settings/ssh.rs`, `settings/integrations.rs`) e
la chiusura dell'app (`on_exit`).

### Riepilogo

| # | Gravità | Stato | Punto | Esito |
| :--- | :--- | :--- | :--- | :--- |
| 2.1 | Medio | Dedotto (Linux, macOS); non riprodotto su Windows | Annullare un clone ferma git ma non quello che git ha avviato | **Corretto** |
| 2.2 | Basso | Riprodotto (test) | Due letture dello stesso account GCM aprono due login nel browser | **Corretto** |
| 2.3 | Basso | Riprodotto (test) | Le risposte di *Settings → SSH* si leggono solo con Settings aperto | **Corretto** |
| 2.4 | Basso | Verificato sul codice (test) | Togliere un server sposta le risposte in arrivo su un altro server | **Corretto** |

Il resto regge. *Hosting browser* e *Init* scartano le risposte vecchie: generazione e numero di
richiesta, cancel controllato prima di inviare, canale chiuso quando la finestra si chiude.
`account_credentials` riceve gli account solo quando cambiano. `secrets::save` conserva le voci
che non sono token (passphrase, chiavi AI). Le passphrase passano al portachiavi su un thread
solo, in ordine. Nessun lock è tenuto durante una richiesta di rete. Gli `unwrap` sui lock
avvelenati non ci sono più.

### 2.1 Annullare un clone ferma git ma non quello che git ha avviato

**Dove**: `crates/ctrlgit-core/src/ops/clone.rs`, `clone_repository_with_progress`.

**Cosa succede**: al cancel il clone faceva `child.kill()` sul solo processo `git`. I processi
che git ha avviato (`git-remote-https`, ssh, `index-pack`, i filtri git-lfs del checkout)
restavano vivi e tenevano aperto lo stderr di git. Su Linux e macOS il thread che lo legge
(`reader.join()`) aspettava che finissero, cioè il resto del download. Su Windows tenevano
aperti i file della cartella mentre `remove_after_kill` provava a toglierla (3 secondi, poi la
lasciava). Gli altri comandi di CtrlGit fermano già tutto l'albero (`run_stoppable`, job object
su Windows, gruppo di processi su Unix); il clone, che avvia git per conto suo, no.

**Correzione**: il clone parte in un gruppo di processi suo (Unix) o in un job object
(Windows), e il cancel usa `stop_process_tree` come gli altri comandi.

**Test**: `tests/clone_cancel.rs`, con un trasporto che resta appeso (`GIT_SSH_COMMAND` che
dorme 60 secondi): il cancel deve tornare entro 20 secondi senza lasciare la cartella. Su
Windows passava anche prima, perché lì lo stderr di git non resta aperto. Su Linux e macOS è
quello che la CI controlla.

### 2.2 Due letture dello stesso account GCM aprono due login nel browser

**Dove**: `crates/ctrlgit-core/src/hosting/gcm.rs`, `CredentialManager::call`.

**Cosa succede**: senza un token della sessione, ogni chiamata faceva il suo `git credential
fill`. Due chiamate partite insieme (la lista del tab Clone e quella del tab Init, o *Add SSH
Key* mentre la lista carica) aprivano due login nel browser.

**Correzione**: si chiede un token a GCM uno alla volta (`asking`). Chi aspetta prende il token
che il primo ha ottenuto, e il suo cancel funziona anche mentre aspetta. La lettura in
background (`quiet_token`, pull request) non aspetta un login in corso: rinuncia e riprova alla
lettura successiva.

**Test**: `hosting::gcm::tests::requests_started_together_ask_gcm_once`,
`hosting::gcm::tests::a_request_waiting_for_a_sign_in_can_be_cancelled`.

### 2.3 Le risposte di *Settings → SSH* si leggono solo con Settings aperto

**Dove**: `crates/ctrlgit-ui/src/settings/ssh.rs`, `tick`, chiamato solo da
`render_settings_content`.

**Cosa succede**: una chiave generata, un *Add SSH Key* o un host tolto, con Settings lasciato
nel frattempo, restavano in attesa. CtrlGit non passava alla chiave nuova (*CtrlGit's key*) e
non salvava il config finché Settings non si riapriva. Chiudendo CtrlGit prima, la chiave
restava su disco senza essere usata.

**Correzione**: `receive_ssh_answers`, chiamato a ogni frame fuori da Settings, legge le
risposte quando ce n'è una attesa e salva il config se cambia. Quando non si aspetta nulla non
fa niente.

**Test**: `app::e2e_tests::ssh::e2e_a_key_made_while_settings_is_left_is_still_used`.

### 2.4 Togliere un server sposta le risposte in arrivo su un altro server

**Dove**: `crates/ctrlgit-ui/src/settings/integrations.rs` (rimozione di un server),
`ForgeTestTarget::Server(index)`.

**Cosa succede**: le risposte di *Test Connection* e di *Add SSH Key* (anche quello che parte
dopo *Generate SSH Key…* dalla scheda di un account) sono legate al server per indice. Togliendo
un server prima, la rimozione azzerava solo lo stato mostrato. La risposta in arrivo finiva sul
server che ne aveva preso il posto: la versione REST API di un Azure DevOps Server veniva salvata
su un altro server, e la chiave generata per un server veniva aggiunta a un altro.

**Correzione**: alla rimozione la risposta del test in corso si scarta. Quelle SSH seguono il
loro server (`ForgeTestTarget::after_server_removed`, `SshPageState::server_removed`), e quelle
del server tolto si scartano.

**Test**: `settings::tests::what_waits_for_a_server_follows_it_when_one_before_it_is_removed`.

## 3. Robustezza e panic

Guardati: gli `unwrap`/`expect`/`panic!` fuori dai test, in tutta l'app; i tagli di stringa e
i calcoli sugli indici del codice nuovo; le posizioni trovate in una copia del testo e usate
sull'originale; il modo in cui il codice nuovo legge risposte dei server inattese; cosa vede
l'utente quando un thread va in panic.

### Riepilogo

| # | Gravità | Stato | Punto | Esito |
| :--- | :--- | :--- | :--- | :--- |
| 3.1 | Medio | Verificato sul codice (test) | Un thread che va in panic lascia la finestra Repository Management impossibile da chiudere | **Corretto** |
| 3.2 | Basso | Riprodotto (test) | Il titolo di una pagina HTML si taglia nel posto sbagliato con alcune lettere | **Corretto** |

Il resto regge. Fuori dai test gli `unwrap` e gli `expect` rimasti sono dimostrabilmente sicuri:
una lista appena controllata non vuota, una regex costante, un servizio letto dalla stessa
config nello stesso frame. I tagli di stringa del codice nuovo usano delimitatori ASCII trovati
nello stesso testo. Le risposte dei servizi si leggono con `text_at` e valori di default, senza
indici fissi. Le pagine sono al massimo `MAX_PAGES` anche quando un server ripete la stessa
pagina. La ricerca delle versioni di Azure DevOps Server termina sempre (versione già provata,
lista finita). Le ricerche senza distinzione di maiuscole delle viste usano regex, oppure solo
`contains`.

### 3.1 Un thread che va in panic lascia la finestra Repository Management impossibile da chiudere

**Dove**: `crates/ctrlgit-ui/src/app.rs` (thread del clone), `modals/init_repo.rs` (creazione,
spazi dei nomi), `modals/hosting_browser.rs` (liste), `settings/integrations.rs` (verifica di GCM,
sign-in, *Test Connection*), `settings/ssh.rs` (controllo della chiave, generazione, *Add SSH
Key*, `known_hosts`).

**Cosa succede**: questi thread rispondono una volta su un canale. Se vanno in panic, o non
partono (`.spawn(...).ok()`), la risposta non arriva mai e chi la aspetta resta "in corso" per
sempre. Clone e creazione sono il caso peggiore: con un lavoro in corso la finestra non si
chiude (`busy()`) e *Cancel* non ha nulla da fermare. Gli altri restano su uno spinner o su
"Testing…". I lavori dei repository usano già `run_caught` (fase 3 della review precedente);
quelli nuovi no.

**Correzione**: `worker::answer_or` legge la risposta e considera il canale chiuso senza risposta
come un errore ("CtrlGit hit an internal error…; details are in ctrlgit_crash.log"). Vale per
init, integrations e SSH, compreso un thread che non è partito. Il clone e le liste dell'hosting
browser, che hanno un canale condiviso, girano dentro `run_caught`; se il thread non parte,
l'errore si mostra subito.

**Test**: `worker::tests::a_thread_that_ends_without_answering_is_an_answer_too`,
`modals::init_repo::tests::a_creation_that_ends_without_answering_frees_the_window`.

### 3.2 Il titolo di una pagina HTML si taglia nel posto sbagliato con alcune lettere

**Dove**: `crates/ctrlgit-core/src/forge.rs`, `extract_html_title`.

**Cosa succede**: le posizioni di `<title>` venivano cercate in `to_lowercase()` del testo e
usate per tagliare l'originale. Alcune lettere cambiano lunghezza in minuscolo (`İ` di 2 byte
diventa `i̇` di 3), quindi una pagina di login in turco ("GİRİŞ") spostava il taglio. Il risultato
era un titolo sbagliato oppure un panic a metà di un carattere. Il panic avveniva nel thread
della richiesta (liste del Clone, pull request, *Test Connection*), che non rispondeva più.

**Correzione**: si cerca in `to_ascii_lowercase()`, che lascia ogni byte al suo posto.

**Test**: `forge::tests` (la pagina con `İ` prima e dentro il titolo).

## 4. Correttezza del core

Guardati: le azioni git arrivate dopo `6af7fe6` (*Reset Local to Here*, checkout di un branch
remoto, riconoscimento delle risposte che il fetch in background non può dare), la creazione di un
repository (`ops/init.rs`), il clone (`ops/clone.rs`), le richieste agli otto servizi (URL,
pagine, parsing, creazione), i token degli account dati a git (`account_credentials.rs`,
`IntegrationsConfig::token_account_for_host`). Per le azioni git è stata usata la checklist
della skill `git-semantics`.

### Riepilogo

| # | Gravità | Stato | Punto | Esito |
| :--- | :--- | :--- | :--- | :--- |
| 4.1 | Medio | Verificato sul codice (test) | Il token di un account va a git anche per un altro servizio sulla stessa macchina | **Corretto** |
| 4.2 | Basso | Riprodotto (test) | GitLab: un gruppo con un nome simile finisce fra un gruppo e i suoi sottogruppi | **Corretto** |

Il resto regge:

- *Reset Local to Here* fa `reset --keep`, non `--hard`, quindi le modifiche non committate
  restano e git rifiuta se le toccherebbe. Prima passa al branch locale, rifiuta durante
  un'operazione in corso, e il reset entra nel reflog (Undo). Il blocco di `--keep` viene
  riconosciuto come quello di un checkout, e quindi passa per l'autostash.
- La creazione di un repository controlla cartella, nome del branch e nome del remote prima di
  creare qualsiasi cosa sul servizio. Se fallisce dopo `git init` il repository resta e si apre.
  I file non sovrascrivono mai file esistenti.
- La creazione sui servizi lascia il repository vuoto (`auto_init` spento), chiede i gruppi
  GitLab dove l'account è almeno Developer e riconosce il nome già usato.
- Le liste dei servizi si fermano a `MAX_PAGES`, seguono il `next` di Bitbucket solo sulla stessa
  API, e trattano un progetto GitLab senza visibilità come privato.

### 4.1 Il token di un account va a git anche per un altro servizio sulla stessa macchina

**Dove**: `crates/ctrlgit-core/src/account_credentials.rs`, `credential_for`;
`crates/ctrlgit-core/src/config.rs`, `token_account_for_host`.

**Cosa succede**: un server si riconosceva dal solo nome host (`forge_host_name` toglie la porta,
come serve alle pull request, che partono da remote SSH con un'altra porta). Con un GitLab su
`git.corp` e un Bitbucket Data Center su `git.corp:7990`, git che chiedeva le credenziali per
`git.corp:7990` riceveva il token di GitLab. Era il primo account con quel nome, e quello del
Bitbucket non veniva mai dato. Il server lo rifiutava, il token finiva fra i rifiutati e il
comando successivo chiedeva la password: il token di un servizio andava all'altro.

**Correzione**: `token_accounts_for_host` restituisce tutti gli account con quel nome. Le
credenziali di git scelgono il primo con lo stesso protocollo e la stessa porta (443 e 80 se non
è scritta). Le pull request continuano a usare il solo nome.

**Test**: `account_credentials::tests::two_services_on_one_machine_each_get_their_own_token`.

### 4.2 GitLab: un gruppo con un nome simile finisce fra un gruppo e i suoi sottogruppi

**Dove**: `crates/ctrlgit-core/src/hosting/gitlab.rs`, `namespaces`.

**Cosa succede**: i gruppi si ordinavano per `full_path` come testo. `-` e `.` vengono prima di
`/`, quindi l'ordine era `acme`, `acme-labs`, `acme/tools`, e `acme/tools` (profondità 1) veniva
disegnato rientrato sotto `acme-labs`.

**Correzione**: si ordina per le parti del percorso.

**Test**: `hosting::tests::gitlab_lists_the_groups_a_member_belongs_to_with_subgroups_under_their_parent`
(con `acme-labs`).

## 5. Layer UI

Guardati: le azioni distruttive arrivate dopo `6af7fe6` e le loro conferme, gli ID egui dei
pannelli nuovi (finestra Repository Management, *Settings → SSH* e *Integrations*), lo stato che
deve cambiare quando cambiano repository o account, e i dialoghi nuovi (passphrase con *Remember
it*, segreti verso l'AI, Init, Clone).

### Riepilogo

| # | Gravità | Stato | Punto | Esito |
| :--- | :--- | :--- | :--- | :--- |
| 5.1 | Medio | Verificato sul codice (test) | Il dialogo nasconde chi chiede una passphrase quando non è ssh | **Corretto** |
| 5.2 | Basso | Verificato sul codice (test) | La passphrase di una chiave generata resta nella memoria dei campi di egui | **Corretto** |
| 5.3 | Medio | Riprodotto (test), segnalato dall'utente | *Show Full File* non centra la modifica che si stava guardando | **Corretto** |

Il resto regge:

- *Reset Local to Here* chiede conferma con i commit che verranno tolti. L'azione viene offerta
  solo per il branch locale che traccia proprio quel remote e punta altrove.
- Il dialogo dei segreti per l'AI mostra i file, può mostrare il testo esatto che parte e non ha
  un tasto Invio predefinito su *Send to AI*. Esc annulla, e non si apre sopra un altro dialogo.
  Se la risposta arriva per un altro repository si scarta: cambiando repository si azzera
  `ai_generating`.
- Gli ID dei pannelli nuovi sono distinti (`id_salt` per ogni lista, `push_id` per ogni server
  e account).
- La cache delle liste della finestra Clone si libera alla chiusura e si rilegge quando un
  account viene ricollegato.

### 5.1 Il dialogo nasconde chi chiede una passphrase quando non è ssh

**Dove**: `crates/ctrlgit-ui/src/askpass_dialog.rs`, `question`.

**Cosa succede**: dopo la correzione 1.1, una domanda che parla di passphrase ma non è quella
esatta di ssh non ha più una chiave. È il caso del prompt *keyboard-interactive* di un server,
che ssh 8.4 e successivi mostrano come `(git@host) Enter passphrase for key '…':`. Per queste
domande il dialogo diceva solo "SSH needs the passphrase of a key." e non mostrava il testo: era
l'unico modo di vedere che la domanda veniva da un server, e chi la chiedeva.

**Correzione**: senza una chiave, la domanda si mostra così come è stata fatta ("SSH asks:" e il
testo). Fa eccezione la domanda di `ssh-keygen` (`Enter passphrase:`), che non nomina niente.

**Test**: `askpass_dialog::tests::a_passphrase_question_not_from_ssh_is_shown_as_asked`.

### 5.2 La passphrase di una chiave generata resta nella memoria dei campi di egui

**Dove**: `crates/ctrlgit-ui/src/settings/ssh.rs`, modulo *Generate New Key*.

**Cosa succede**: egui conserva per ogni campo di testo una cronologia di annullamento, con le
versioni del testo digitato. Dopo *Generate* o *Cancel* i campi della passphrase la tenevano in
memoria fino alla chiusura di CtrlGit. Il dialogo della passphrase di askpass invece la toglie
alla chiusura.

**Correzione**: i due campi hanno un ID fisso e il loro stato si toglie dopo *Generate* e
*Cancel*. I testi del modulo erano già sovrascritti dal `Drop` del modulo.

**Test**: `app::e2e_tests::ssh::e2e_a_key_made_while_settings_is_left_is_still_used` (una
cronologia con la passphrase non c'è più dopo *Generate*).

### 5.3 *Show Full File* non centra la modifica che si stava guardando

Segnalato durante la review: "quando attivo show full file … la centratura delle diff è
imperfetta, punta a vanvera".

**Dove**: `crates/ctrlgit-ui/src/inspector/diff_view.rs` (`ScrollAnchor`, `DiffLayout::anchor_at`,
il rendering della diff); `crates/ctrlgit-ui/src/app/compare_view.rs`
(`compare_keep_change_in_view`, `Stream::change_in_view`).

**Cosa succede**: nella diff, passando da "solo modifiche" a "file intero" (e viceversa) si teneva
in cima la riga che era in cima prima. Con "solo modifiche" però più hunk stanno insieme nella
vista, e la riga in cima può appartenere a un hunk diverso da quello della modifica guardata: nel
file intero quella riga è anche centinaia di righe sopra la modifica. Con tre modifiche alle righe
300, 500 e 700, dopo *Next Change* sulla seconda, il file intero si apriva dalla riga 300 e la riga
500 restava fuori vista. Se la vista era in cima, si centrava la prima modifica invece di quella su
cui ci si era posizionati. In Compare, il file intero andava alla prima modifica del file in cima;
tornando a "solo modifiche" si teneva lo spostamento in pixel, cioè un'altra parte del file.

**Correzione**: quando cambia il contenuto della diff (un altro numero di righe: file intero o solo
modifiche, spazi mostrati o no), si porta al centro la modifica che era in vista. È quella attiva
(su cui ci si è posizionati, o quella dell'apertura) se è in vista, altrimenti quella più vicina al
centro. La si ritrova nella diff nuova dai numeri della sua prima riga. Quando cambia solo la forma
(larghezza, a capo, modo affiancato) resta ferma la riga in cima, come prima. Compare fa lo stesso
con la modifica in vista fra i file disegnati, in entrambe le direzioni.

**Test**: `app::e2e_tests::diffs::e2e_the_whole_file_opens_on_the_change_that_was_in_view` e
`app::e2e_tests::compare::e2e_compare_keeps_the_change_stepped_to_through_the_whole_file`.
Entrambi falliscono senza la correzione. `e2e_the_diff_keeps_its_line_through_resizes_wrap_and_the_whole_file`
ora controlla che, col file intero, la modifica in vista resti in vista.

## 6. Prestazioni

Guardati, con la checklist della skill `performance`: il codice per frame arrivato dopo
`6af7fe6` e quello cambiato da questa review (pagine *Settings → SSH* e *Integrations*, finestra
Repository Management, dialogo della passphrase, centratura della diff), i processi git e gli
accessi al disco che aggiunge, le cache e chi le libera. Poi i benchmark in release sui
repository grandi (`scripts/bench_repos.py`), su `7d6e648` (prima della review) e sul codice
attuale.

### Riepilogo

| # | Gravità | Stato | Punto | Esito |
| :--- | :--- | :--- | :--- | :--- |
| 6.1 | Medio | Riprodotto (misura) | Il controllo di fiducia blocca la finestra all'apertura: 440 ms con 20 submodule | **Corretto** |
| 6.2 | Basso | Verificato sul codice | La centratura della diff guarda tutti i blocchi a ogni frame | **Corretto** |

Tutti e due sono stati introdotti da correzioni di questa review (1.2 e 5.3) e sono stati trovati
qui, prima di un rilascio.

Il resto regge. Per frame si fanno solo lock e confronti di poche stringhe (`ssh::set_ssh`,
`passphrase::set_storage`, gli account per le credenziali, `secrets::status`), e non si accede al
disco né si avviano processi. Le liste nuove (spazi dei nomi, repository, template di
`.gitignore`, `known_hosts`) disegnano solo le righe in vista (`show_rows`). Le righe del Clone
si ricostruiscono solo quando cambiano lista o ricerca. La cache delle liste ha un limite in byte
(16 MB) e si libera alla chiusura della finestra. Il controllo della cartella di destinazione si
rifà solo quando cambiano cartella o nome. Le richieste ai servizi sono al massimo `MAX_PAGES`,
ognuna con un suo cancel.

### Benchmark (Windows 11, release, `7d6e648` → ora)

| Misura | Prima | Ora |
| :--- | :--- | :--- |
| refresh completo / tick di refresh (5 000 modifiche) | 89.7 / 45.4 ms | 89.2 / 44.1 ms |
| diff da 100k righe, unificata: idle / scroll | 0.66 / 1.00 ms | 0.66 / 1.00 ms |
| diff da 100k righe, affiancata: idle / scroll | 0.75 / 1.09 ms | 0.74 / 1.09 ms |
| Ctrl+F nella diff da 100k righe (mediana) | 5.79 ms | 5.70 ms |
| grafo da 30 000 commit: idle / scroll / fino alla fine | 1.00 / 0.96 ms / 392 ms | 0.84 / 0.81 ms / 389 ms |
| Compare, 5 000 file: scroll / salto fino alla diff / tutto il flusso | 0.46 / 5.89 / 0.84 ms | 0.47 / 6.00 / 0.86 ms |
| memoria alla fine di `bench_workflows` / dopo Compare | 32.7 / 11.7 MB | 32.5 / 11.7 MB |

Le differenze stanno nel rumore della misura (±5%): nessun percorso è peggiorato.

### 6.1 Il controllo di fiducia blocca la finestra all'apertura

**Dove**: `crates/ctrlgit-ui/src/app/repo_tabs.rs` (`trust_needed`, chiamato da
`open_repository_now` e all'avvio da `from_context`); `crates/ctrlgit-core/src/trust.rs`.

**Cosa succede**: con la correzione 1.2 il controllo legge la config di ogni submodule estratta,
con un `git config` ciascuna, ma girava ancora sul thread della UI. Con 20 submodule servono
**441 ms** (mediana di 5, release, misurata con `tests/repo_trust.rs::bench_trust_check`), contro
circa 50 ms di prima. Sotto un antivirus aziendale ogni processo costa da 100 ms a 1 s: secondi
di finestra bloccata a ogni apertura di un repository non ancora visto nella sessione, e
all'avvio.

**Correzione**: `start_trust_check` fa il controllo su un thread. Il repository aperto resta sullo
schermo (all'avvio, la finestra vuota) finché `take_trust_check`, letto a ogni frame, apre quello
nuovo o chiede la fiducia. Un controllo finito senza risposta chiede la fiducia. Se si chiede di
aprire un altro repository prima della risposta, il controllo in sospeso si scarta: la sua
risposta, arrivata dopo, non apre e non chiede nulla. All'avvio la risposta apre il repository
come faceva l'avvio (`open_at_startup`), non come un cambio di repository: con il cambio, la barra
delle schede mancava nei primi frame (trovato da due test e2e che fallivano solo sotto carico). Il controllo conta fra le letture in corso
(`reads_pending`), che i test aspettano; `CtrlGitApp::started` (solo nei test) crea l'app e aspetta
la risposta. Il controllo è lo stesso di git, non una lettura in process: per la sicurezza deve
restare esatto.

**Test**: `app::e2e_tests::repos::e2e_a_repository_that_runs_commands_opens_only_once_trusted`
(il controllo parte su un thread e il repository aperto resta),
`e2e_at_startup_a_repository_that_runs_commands_waits_to_be_trusted` (all'avvio, nulla del
repository viene letto prima della risposta),
`e2e_a_repository_left_before_it_was_looked_at_does_not_open_later`.

### 6.2 La centratura della diff guarda tutti i blocchi a ogni frame

**Dove**: `crates/ctrlgit-ui/src/inspector/diff_view.rs`, `DiffLayout::block_in_view`.

**Cosa succede**: la correzione 5.3 calcola a ogni frame la modifica in vista più vicina al centro
(`anchor_at`, per centrarla se la diff cambia), passando su tutti i blocchi della diff: O(blocchi)
per frame, contro la regola "ogni frame costa ciò che è sullo schermo".

**Correzione**: il primo blocco che finisce sotto la cima della vista si trova per bisezione (i
blocchi sono in ordine), e si guardano solo i blocchi in vista. I benchmark sopra sono stati
misurati con questa versione.

## 7. Piattaforme

Guardati: i blocchi `cfg(windows)`, `cfg(unix)` e `cfg(target_os = "macos")` arrivati dopo
`6af7fe6` o cambiati da questa review: l'ssh di sistema (`System32\OpenSSH`) del modo *Local SSH
agent*, l'ACL delle chiavi generate (`ssh/keys.rs`), `known_hosts`, askpass (socket, variabili per
ssh e git), il percorso delle chiavi nelle domande di ssh (`ssh/passphrase.rs`), lo stop
dell'albero di processi su Unix (`git/exec.rs`, clone). Le cartelle "home" usate dal codice nuovo
sono state confrontate con quelle che usano git e ssh.

### Riepilogo

| # | Gravità | Stato | Punto | Esito |
| :--- | :--- | :--- | :--- | :--- |
| 7.1 | Medio | Riprodotto (git 2.56 per Windows) | Su Windows CtrlGit non usa la cartella home di git | **Corretto** |
| 7.2 | Basso | Riprodotto (test) | Togliere un host da un `known_hosts` che è un link sostituisce il link con un file | **Corretto** |
| 7.3 | Basso | Verificato sul codice (sorgente di OpenSSH per Windows 8.1) | Windows 10, *Local SSH agent*: un host nuovo non viene mai chiesto | **Corretto** |

Il resto regge:

- La chiave privata generata ha su Windows un'ACL con il solo utente, impostata alla creazione
  (`CreateFileW` con il descrittore), e su Unix `0600` in una `.ssh` `0700`.
  `tests/ssh_keys_interop.rs` la fa leggere a tutti gli `ssh-keygen` trovati, compreso quello di
  sistema di Windows, che rifiuta una chiave leggibile da altri.
- `GIT_SSH_COMMAND` e l'helper delle credenziali scrivono i percorsi fra apici con `/`, come li
  vuole la `sh` di Git for Windows; le domande di ssh con `/c/Users/…` (ssh di Git for Windows),
  `C:\Users\me/.ssh/…` (ssh di Windows) e `C:/…` si riconoscono come lo stesso file, senza
  distinzione di maiuscole.
- askpass ascolta su Unix in una cartella nuova `0700`, su Windows su una porta di loopback che
  risponde solo a chi ha il token.
- Su Unix lo stop manda `SIGTERM` al gruppo (git toglie i suoi lock), poi `SIGKILL` dopo 2
  secondi; senza prompt git gira in una sessione sua (`setsid`), con i prompt in un gruppo suo.
- macOS: clippy `--target aarch64-apple-darwin` pulito per `ctrlgit-core` e `ctrlgit-ui`; i
  confronti dei percorsi del controllo di fiducia sono senza maiuscole come su Windows.

### Verifica su Linux e macOS

- Linux, Docker `rust:1-trixie`, con le correzioni: `cargo fmt --check` e clippy `-D warnings`
  puliti; 8 test falliti su circa 1.200, tutti della famiglia nota del container (status,
  indice, conflitti, `a_config_edit_made_outside_the_app_just_before_a_read_is_seen`, e il
  binario `conflict_editor_e2e`), che fallisce a caso lì anche su `main`. Nessuno di ssh,
  askpass, fiducia o `known_hosts`; i test nuovi passano, compreso quello del link.
- Windows: suite completa 1.213 test passati, 0 falliti; fmt e clippy puliti.
- macOS: clippy `--target aarch64-apple-darwin -D warnings` pulito per `ctrlgit-core` e
  `ctrlgit-ui`. I test non si possono eseguire da qui.

### 7.1 Su Windows CtrlGit non usa la cartella home di git

**Dove**: `crates/ctrlgit-core/src/ssh/mod.rs` (`home_dir`, `ssh_dir`, `known_hosts_path`),
`trust.rs` (`expand_home`), `git/inproc.rs` (la config globale letta da gix);
`apps/ctrlgit/src/main.rs`.

**Cosa succede**: Windows non imposta `HOME`. Git for Windows allora prende
`%HOMEDRIVE%%HOMEPATH%` se la cartella esiste, altrimenti `%USERPROFILE%`, e passa quella `HOME`
a tutto ciò che avvia: il suo ssh (`known_hosts`, `~`), gli hook. Riprodotto con git 2.56: senza
`HOME`, con `HOMEDRIVE`/`HOMEPATH` su un'altra cartella, l'ssh avviato da git vede quella. Sulle
macchine di un dominio `HOMEDRIVE` è spesso una share di rete (`H:\`). CtrlGit invece:

- *Settings → SSH → Known Hosts* elencava `%USERPROFILE%\.ssh\known_hosts` (con
  `BaseDirs`, che ignora anche una `HOME` impostata): **Remove** toglieva l'host da un file che
  l'ssh di git non legge, e "la chiave dell'host è cambiata" restava;
- gix legge la config globale da `HOME`, altrimenti dal profilo: le letture in process potevano
  vedere un'altra `~/.gitconfig` di git (nome, `core.autocrlf`, alias);
- un `~` nel percorso della chiave e in `init.templateDir` (controllo di fiducia) era il profilo.

Nel modo *Local SSH agent*, invece, git avvia l'ssh di Windows, che legge sempre il profilo.

**Correzione**: all'avvio, su Windows, se `HOME` non c'è e la home di git non è il profilo,
CtrlGit imposta `HOME` a quella di git (`launch_env::git_home_to_set`, prima di ogni thread come
già per `PATH` su macOS): gix, CtrlGit e i processi avviati vedono la stessa. Le cartelle SSH
seguono l'ssh del modo (`ssh::home_of`): `HOME` per quello di git, il profilo per quello di
Windows; la lista *Known Hosts* si rilegge se il file cambia. La ricerca delle CLI (Claude Code,
Cargo, Scoop) resta sul profilo, dove gli installer le mettono.

**Test**: `launch_env::tests::git_s_home_is_the_home_drive_and_path_when_home_is_unset_and_that_folder_exists`,
`launch_env::tests::git_for_windows_reads_its_global_config_in_the_home_named` (Windows: la
config globale che git legge è nella cartella indicata),
`ssh::tests::the_home_of_ssh_is_git_s_home_but_for_the_system_s_ssh_on_windows`,
`settings::ssh::tests::the_known_hosts_listed_are_read_again_when_ssh_reads_another_file`.

### 7.2 Togliere un host da un `known_hosts` che è un link sostituisce il link con un file

**Dove**: `crates/ctrlgit-core/src/ssh/known_hosts.rs`, `replace_file`.

**Cosa succede**: il file nuovo veniva scritto accanto a `~/.ssh/known_hosts` e rinominato sopra.
Con `known_hosts` link a una cartella di dotfiles, il link diventava un file normale: la
cartella dei dotfiles non cambiava e da lì in poi i due file divergevano.

**Correzione**: se `known_hosts` è un link, si sostituisce il file a cui punta.

**Test**: `ssh::known_hosts::tests::a_known_hosts_that_is_a_link_stays_a_link` (fallisce senza la
correzione; su Windows serve la modalità sviluppatore per creare il link, altrimenti si salta).

### 7.3 Windows 10, *Local SSH agent*: un host nuovo non viene mai chiesto

**Dove**: `crates/ctrlgit-core/src/askpass.rs`, `let_git_ask` e `forbid_prompts`.

**Cosa succede**: CtrlGit dice a ssh di chiedere a lui con `SSH_ASKPASS` e
`SSH_ASKPASS_REQUIRE=force`. `SSH_ASKPASS_REQUIRE` esiste da OpenSSH 8.4. L'ssh di Windows 10 è la
8.1, che usa askpass solo se `DISPLAY` è impostata (`read_passphrase` in `readpass.c` di
PowerShell/openssh-portable v8.1.0.0); Windows non la imposta mai. Nel modo *Local SSH agent*, con
*Ask*, un host mai visto falliva con "Host key verification failed" invece di aprire il dialogo.
Su Windows 11 (9.5) e con l'ssh di Git for Windows non succede.

**Correzione**: su Windows, quando ssh deve chiedere a CtrlGit e `DISPLAY` non c'è, si dà
`DISPLAY=:0`. Non cambia altro: ssh la usa solo per l'inoltro di X11, che git non chiede.

**Test**: `askpass::tests::ssh_is_told_to_ask_ctrlgit_in_the_ways_every_version_reads`. Non
provato con un Windows 10 vero.

## 8. Test

Strumenti: `cargo llvm-cov` 0.9.1 su tutto il workspace (Windows), `cargo nextest` 0.9.151 con
tre giri completi della suite (un processo per test, in parallelo), più ripetizioni mirate
(`--stress-count`) del test instabile.

### Censimento

- **1.215 test** (1.213 alla fine della fase 7), 12 ignorati. Un giro con nextest: 300–310 s.
- **Copertura**: **87,9% delle righe** del workspace (12.657 scoperte su 104.958; 85,8% alla
  review precedente). Il codice nuovo è quasi tutto sopra il 90%:

| Copertura | Righe scoperte | File |
| ---: | ---: | :--- |
| 79,4% | 44 | `ctrlgit-core/src/ops/clone.rs` (prima dei test di 8.2) |
| 80,2% | 138 | `ctrlgit-core/src/askpass.rs` |
| 82,8% | 40 | `ctrlgit-core/src/ops/init.rs` (prima dei test di 8.3) |
| 88,1% | 65 | `ctrlgit-ui/src/app/repo_tabs.rs` |
| 88,9% | 93 | `ctrlgit-ui/src/settings/integrations.rs` |
| 89,8% | 100 | `ctrlgit-ui/src/modals/init_repo.rs` |
| 89,9% | 109 | `ctrlgit-ui/src/settings/ssh.rs` |
| 92,4% | 33 | `ctrlgit-core/src/trust.rs` |
| 94,2–100% | | `hosting/*` (GCM 94,3%), `secrets.rs` 97,7%, `ssh/*` 91–99%, `account_credentials.rs` 97,5% |

  Le righe di `askpass.rs` che restano scoperte (`run_as_askpass`, `run_as_credential_helper`)
  girano nel processo che git avvia: `apps/ctrlgit/tests/askpass.rs` le esegue con il binario vero,
  ma la copertura dei processi figli non entra nel conto. Restano davvero senza test
  `forget_credentials` (*Forget Saved Credentials*: un test toccherebbe il portachiavi vero) e il
  ramo del controllo di fiducia per una submodule il cui thread va in panic.
- **I più lenti**, sotto carico, sono gli stessi della review precedente e confrontano le letture
  in process con git: `pages_give_the_rows_of_a_full_read_in_process_and_with_git` (300 s, la
  durata della suite), `whole_conflicts_agree_with_git_on_random_merges` (195 s),
  `conflict_reads_match_git_test` (92 s), `ambiguous_edits_align_like_git` (74 s),
  `a_selected_row_of_a_modification_is_staged_unstaged_or_discarded_in_its_place` (71 s),
  `e2e_a_commit_deep_in_the_history_is_brought_into_view` (66 s). Nessun test nuovo fra questi.
- **Instabili**: uno in tre giri (8.1). Le attese a tempo fisso dei test e2e nuovi servono solo
  a controllare che qualcosa *non* succeda, quindi non dipendono dal carico.

Verifica finale: suite completa su Windows 1.215 test passati, 0 falliti; fmt e clippy (Windows e
macOS) puliti.

### Riepilogo

| # | Gravità | Stato | Punto | Esito |
| :--- | :--- | :--- | :--- | :--- |
| 8.1 | Basso | Riprodotto una volta (nextest, 1 giro su 3); non riprodotto in 87 ripetizioni | `turning_in_process_reads_off_sends_refresh_conflict_and_ref_reads_through_git` fallisce sotto carico senza dire perché | **Corretto in parte**: ora dice perché |
| 8.2 | Basso | Verificato sul codice | Il cancel di un clone in una cartella vuota già esistente, e il rifiuto di una cartella piena o di un file, non erano provati | **Corretto** (test) |
| 8.3 | Basso | Verificato sul codice | I controlli che fermano la creazione di un repository prima di fare qualcosa non erano provati | **Corretto** (test) |

### 8.1 Un test delle letture in process fallisce sotto carico senza dire perché

**Dove**: `crates/ctrlgit-core/tests/inproc_setting.rs`; `crates/ctrlgit-core/src/repo.rs`,
`read_or_git`.

**Cosa succede**: in un giro completo su tre, con le letture in process attive, la lista dei ref
è passata a `git for-each-ref`. È il ripiego previsto quando la lettura in process dà errore,
ma il motivo va solo in `log::debug!`, che nei test nessuno raccoglie. Da solo (15 volte) e con
sei copie in parallelo (72 volte) il test passa sempre. Per il prodotto non è un errore: si
legge con git, più lentamente.

**Correzione**: il test raccoglie i messaggi di ripiego ("fell back to git: …") e li mette nel
messaggio del controllo che fallisce. La causa resta da trovare la prossima volta che capita.

### 8.2 Il cancel di un clone in una cartella vuota già esistente non era provato

**Dove**: `crates/ctrlgit-core/src/ops/clone.rs`, `clone_repository_with_progress`.

**Cosa succede**: un clone annullato deve togliere la cartella se l'ha creata lui, e solo
svuotarla se l'utente ne aveva scelta una vuota. Il secondo ramo non era eseguito da nessun test,
come il rifiuto di una cartella con dei file o di un file.

**Test**: `tests/clone_cancel.rs` (ora anche con una cartella vuota scelta, che resta e resta
vuota), `ops::tests::a_clone_refuses_a_folder_with_files_and_a_file`. Il codice era giusto.

### 8.3 I controlli che fermano la creazione di un repository non erano provati

**Dove**: `crates/ctrlgit-core/src/ops/init.rs`, `initialize_repository` e `check_new_repository`.

**Cosa succede**: un branch che git rifiuterebbe (vuoto, `a..b`, `-b`), un remote senza nome o con
un nome che sembra un'opzione (`--mirror`), un URL vuoto: la creazione deve fermarsi prima di
creare la cartella. Erano provati solo dalla finestra, per alcuni casi.

**Test**: `ops::init::tests::a_plan_git_would_refuse_makes_nothing`. Il codice era giusto.

## 9. Manutenibilità

Guardati: le dimensioni dei file dopo `6af7fe6`, le funzioni pubbliche dei moduli nuovi senza
uso (o usate solo dai test), le parti ripetute del codice nuovo, e `ARCHITECTURE.md` confrontato
con il codice, comprese le correzioni di questa review.

### Riepilogo

| # | Gravità | Stato | Punto | Esito |
| :--- | :--- | :--- | :--- | :--- |
| 9.1 | Basso | Verificato sul codice | Lo stesso "thread con una risposta" scritto sette volte, e la copia di `settings/ssh.rs` con un commento ormai falso | **Corretto** |
| 9.2 | Basso | Verificato sul codice | `trust_needed`, usato solo dai test, ripeteva la decisione di fiducia invece di usare quella dell'app | **Corretto** |
| 9.3 | Basso | Verificato sul codice | Tre funzioni diverse espandevano `~`, con tre idee diverse della cartella home | **Corretto** |
| 9.4 | Basso | Verificato sul codice | `ARCHITECTURE.md` non descriveva il controllo di fiducia e non era allineato a diverse correzioni | **Corretto** |

Il resto regge:

- Nessun file nuovo è esploso: i più grandi sono `modals/hosting_browser.rs` (1.481 righe),
  `settings/ssh.rs` (1.309), `modals/init_repo.rs` (1.215) e i test dell'hosting (1.221);
  `templates/index.rs` (1.582) è generato da `scripts/update_templates.py`. `app.rs` è cresciuto
  di 273 righe e `config.rs` di 534, per le impostazioni nuove.
- Nei moduli nuovi del core nessuna funzione pubblica è senza uso. Una sola è usata solo dai
  test, `gcm::CredentialManager::use_helper`, ed è dichiarata come aggancio per i test
  (`#[doc(hidden)]`).

Verifica: suite completa su Windows 1.215 test passati, 0 falliti; fmt e clippy (Windows e macOS)
puliti.

### 9.1 Lo stesso "thread con una risposta" scritto sette volte

**Dove**: `crates/ctrlgit-ui/src/settings/integrations.rs` (verifica di GCM, sign-in, *Test
Connection*), `modals/init_repo.rs` (i valori di git), `settings/ssh.rs` (`on_thread`).

**Cosa succede**: canale da una risposta, thread con un nome, `send`, `request_repaint`: ripetuto
a mano in ogni punto, mentre `settings/ssh.rs` aveva già un helper, privato. Il suo commento
diceva che, se il thread non parte, la pagina resta "in corso": dalla correzione 3.1 non è più
vero (`answer_or` lo legge come risposta persa).

**Correzione**: `worker::on_thread`, accanto a `answer_or`, usato da SSH, Integrations e Init.
Restano scritti a mano i thread che inviano solo a certe condizioni (gli spazi dei nomi dell'Init,
scartati se annullati; la creazione, con il suo avanzamento) e quelli di `app.rs`, che usano
`run_caught`.

### 9.2 `trust_needed` ripeteva la decisione di fiducia per i test

**Dove**: `crates/ctrlgit-ui/src/app/repo_tabs.rs`.

**Cosa succede**: dopo la correzione 6.1 l'app decide con `trust_known` e il controllo su un
thread; `trust_needed`, rimasto solo per un test, rifaceva la stessa decisione a modo suo. Il
test controllava quindi una copia, non il codice dell'app.

**Correzione**: tolto; `e2e_a_repository_that_runs_commands_opens_only_once_trusted` usa
`trust_known`.

### 9.3 Tre funzioni diverse espandevano `~`

**Dove**: `crates/ctrlgit-core/src/ssh/mod.rs` (`expand_home`), `trust.rs` (`expand_home`),
`crates/ctrlgit-ui/src/modals/clone_repo.rs` (`expand_home`).

**Cosa succede**: la prima usava la home di git e leggeva anche `~\` come Git for Windows; la
seconda, fino alla fase 7, il profilo e solo `~/`; la terza `HOME` o `USERPROFILE`, senza `~\`.
Lo stesso `~` poteva quindi indicare cartelle diverse a seconda del punto.

**Correzione**: una sola, `ssh::expand_home` (con `~` da solo uguale alla home, senza separatore
in fondo); la cartella della finestra Clone e Init la usa sul testo senza spazi.

**Test**: `ssh::tests::a_key_in_the_home_folder_is_found_from_a_tilde` (ora anche `~`).

### 9.4 `ARCHITECTURE.md` non era allineato al codice

**Dove**: `docs/ARCHITECTURE.md`.

**Cosa succede**: il controllo di fiducia (`trust.rs`), arrivato con la v0.18, compariva solo
nell'albero dei file, e dalla fase 6 gira su un thread (`start_trust_check`, `take_trust_check`).
`worker::answer_or` non era nel modello di concorrenza. La sezione SSH diceva che il cancel del
clone fermava solo git, che `known_hosts` era sempre `~/.ssh` del profilo, che l'ssh di Windows
legge `SSH_ASKPASS_REQUIRE`, e che le risposte di *Settings → SSH* si leggono solo con Settings
aperto. Anche il commento di `SSH_DIR_ENV` parlava della home di prima.

**Correzione**: una voce sul controllo di fiducia (cosa conta, le submodule, il thread, cosa
succede quando si chiede un altro repository), `on_thread`/`answer_or` nel modello di
concorrenza, la sezione SSH (cartella home per modo, link, `DISPLAY`, `receive_ssh_answers`),
il cancel del clone e `launch_env` per Windows.

## Richieste di fine review

Verifica (Windows): suite completa 1.217 test passati, 0 falliti; fmt e clippy (Windows e macOS)
puliti. Linux nativo (`omarchy`, Arch, Rust 1.99.1, git 2.56) sul commit `69f5fdd`: fmt e clippy
`-D warnings` puliti, **1.236 test passati, 0 falliti**, 12 ignorati di proposito (portachiavi,
rete, benchmark). I fallimenti casuali di indice, conflitti e status del container `rust:1-trixie`
qui non ci sono: erano del container.

### File di testo aperti in Hex Diff (`doxy.conf.template`)

Segnalato il 2026-11-13. Due cause, tutte e due riprodotte.

**Dove**: `crates/ctrlgit-core/src/hex_diff.rs` (`is_binary_diff_text`, `is_lfs_pointer_diff`);
`crates/ctrlgit-ui/src/app/diffs.rs` (`is_hex_diff_active`), `app/graph_tab.rs` e
`app/actions.rs` (il toggle Hex).

**Cosa succede**:

- Un diff era "binario" se conteneva `" differ\n"` in un punto qualsiasi, anche nel testo del
  file: la regola cercava la riga di git `Binary files a/x and b/x differ`. Ogni configurazione di
  Doxygen ha nei commenti "…whose names only differ" a fine riga (verificato su
  `embedded_boilerplate/doxy.conf`, riga 496). Lo stesso valeva per `GIT binary patch` e per un
  testo che cita un puntatore Git LFS (un README).
- La scelta del toggle Hex era una sola per tutta la diff, azzerata solo chiudendola o cambiando
  repository: premuto su un file, restava valida per ogni file aperto dopo.

**Correzione**: contano solo le righe di git (una riga del file nel diff inizia con `+`, `-` o
spazio). Un diff è di un puntatore LFS solo se ogni riga del file è una riga di puntatore. La
scelta Hex vale per il file su cui è stata fatta (`hex_diff_override: Option<(path, bool)>`):
un altro file si apre per quello che è, e tornando al primo la scelta è ancora lì.

**Test**: `app::e2e_tests::diffs::e2e_a_text_file_opens_as_text_and_hex_stays_with_the_file_it_was_chosen_for`
(entrambe le metà falliscono senza la loro correzione), `hex_diff::tests` (Doxygen, README con un
puntatore, le due forme di git).

### Stage, unstage e discard di una cartella in Changes

Richiesta del 2026-11-13.

**Dove**: `crates/ctrlgit-ui/src/inspector/file_tree.rs` (`render_working_tree_node`, menu di una
cartella).

**Cosa fa**: nella vista ad albero, tasto destro su una cartella: *Stage Folder* e *Discard
Changes in Folder...* nella lista Unstaged, *Unstage Folder* in Staged. I file sono quelli della
lista sotto la cartella, a qualunque profondità (raccolti solo mentre il menu è aperto), e vanno
alle azioni che già usa la selezione multipla: `StageFiles` → `ops::stage_files`, `UnstageFiles`
→ `ops::unstage_files` (con il vecchio nome dei rinominati), `DiscardFiles` → la conferma
distruttiva, che dice quanti file e nomina i primi cinque. Le operazioni del core dividono i
percorsi con `command_line_batches`: un solo `git add` o `git reset` finché i percorsi stanno su
una riga di comando. Il core non è cambiato.

**Test**: `app::e2e_tests::changes::e2e_a_folder_stages_unstages_and_discards_everything_under_it`
(tre livelli di cartelle e un file non tracciato; un solo `git add`; Annulla conserva i file,
la conferma scarta solo quelli della cartella).
