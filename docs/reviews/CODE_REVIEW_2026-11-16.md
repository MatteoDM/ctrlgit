# Terza code review completa (2026-11-16)

Review del codice scritto dopo la seconda review completa: `7d6e648..a5881d7` su `main`
(v0.18.0 + 3 commit → v0.21.0 + 59 commit). Stesso metodo, stesse gravità e stessi stati di
verifica di `PIANO_CODE_REVIEW.md`, `CODE_REVIEW_2026-11.md` e `CODE_REVIEW_2026-11-12.md`; la
passata UX segue `UX_REVIEW_2026-11-14.md`.

## Perché

La seconda review si è chiusa sul commit `7d6e648`. Dopo sono arrivati 77 commit e tre release
(v0.19–v0.21), più il lavoro dei quattro stream paralleli non ancora rilasciato: circa 40.000 righe
di Rust in 209 file, mai riviste. Il codice nuovo tocca punti delicati:

- **token e servizi di hosting**: pull request di Bitbucket, creazione di pull request con le API
  REST di cinque servizi, stato della CI, apertura di un commit sul suo servizio, controllo di
  nuove versioni in rete;
- **operazioni che riscrivono la storia o i file**: rebase che sposta i branch impilati,
  autosquash con `amend!` (`fixup -C`), ripristino di file da un commit o da Compare, pulizia dei
  branch uniti o spariti, commit persi e stash scartati, discard nel Cestino;
- **repository enormi**: clone parziali, sparse e shallow, cartelle di sparse-checkout, stato
  letto in-process con indice sparse e fsmonitor;
- **UI**: command palette riscritta, finestra Create Pull Request, range-diff, `git log -L`,
  ricerca nel codice, anteprima dei conflitti, schede ripristinate all'avvio, integrazione con i
  file manager.

## Ambito

`git diff 7d6e648..a5881d7`: 209 file Rust, +39.946 / −2.202 righe. Il resto dell'app è stato
rivisto due volte e si guarda solo dove il codice nuovo ci passa.

## Metodo

- Gravità: **Critico** (perdita di dati, credenziali esposte, esecuzione di codice) · **Alto**
  (crash, risultato sbagliato senza avviso) · **Medio** (comportamento scorretto ma visibile,
  prestazioni) · **Basso** (pulizia, stile, manutenibilità).
- Stato di verifica: **Riprodotto** · **Verificato sul codice** · **Dedotto**. Un punto riportato
  da un subagente e non ancora controllato sul codice è scritto **Non verificato**.
- Formato di ogni punto: **Dove** (file:riga), **Cosa succede**, **Riproduzione**, **Correzione
  proposta**, **Test di regressione**.
- **Prima la review, poi le correzioni**: nessuna correzione prima della risposta di Matteo sulle
  fasi del piano.

| Controllo | Come | Modello |
| :--- | :--- | :--- |
| Baseline | skill `verify` completa (fmt, clippy Linux e `aarch64-apple-darwin`, suite intera) su Linux nativo (`omarchy`) | — |
| Correttezza | subagenti per area, solo punti verificati con file, riga e scenario che fallisce | Opus, effort high |
| Semantica git | skill `git-semantics` su ogni azione nuova che esegue git o riscrive la storia | Opus |
| Completezza | skill `feature-completeness` e i suoi test | Opus |
| Sicurezza | `/security-review` sul codice di account, token, servizi di hosting e rete | Opus |
| Prestazioni | skill `performance`: `scripts/bench_repos.py` e i `bench_*` in release, confrontati con i numeri precedenti | — |
| Finestra vera | skill `run-app` su Xvfb, `CTRLGIT_CONFIG_DIR` in una cartella di prova | — |
| Documentazione | `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` contro il codice | Sonnet |
| UX | passata come `UX_REVIEW_2026-11-14.md` sulle funzioni nuove | Fable |

Aree della correttezza:

1. **Servizi di hosting e CI**: `forge*`, `create_pr*`, `proposal`, `ci_status`, `autolinks`,
   finestra Create Pull Request, controllo aggiornamenti.
2. **Operazioni git del core**: ripristino file, upstream, pulizia branch, branch impilati,
   autosquash, `log -L`, `git grep`, range-diff, anteprima conflitti, commit persi, Cestino,
   template e storico dei messaggi, co-autori.
3. **Repository enormi e letture gix**: `speedups`, `status_choice`, indice e checkout sparse,
   fsmonitor, clone parziali e shallow, finestra Sparse Checkout.
4. **Viste della UI**: command palette, inspector, prompt modal, schede ripristinate, dialoghi,
   sidebar, grafo first-parent, file tree, editor, trascinamento di cartelle.
5. **Impostazioni, config e piattaforme**: `config.rs`, pagine Settings, integrazione con
   Explorer e i file manager di Linux e macOS, Cestino, scorciatoie.

## Fasi e stato

| Fase | Stato |
| :--- | :--- |
| 0. Baseline automatica | fatta: tutto verde (sotto) |
| 1. Correttezza per aree | fatta: 5 subagenti, punti ricontrollati |
| 2. Semantica git | fatta |
| 3. Completezza delle funzioni | fatta |
| 4. Sicurezza | fatta: 2 punti alti, 2 medi |
| 5. Prestazioni | fatta: benchmark invariati, tranne un frame idle (B23) |
| 6. Percorsi dell'utente | fatta: 4 subagenti, 47 test e2e, 24 falliti su 24 punti nuovi (sezione 6) |
| 7. Passata avversaria | fatta (Fable): 3 punti nuovi riprodotti e una nota; diventa un controllo fisso della skill |
| 8. Documentazione | fatta |
| 9. UX | fatta |
| 10. Piano di correzione | fasi 0–8 fatte (sezione 12); verifiche su Windows fatte (sezione 13), restano i punti W2 e W21 (ROADMAP) e quelli non provati; baseline finale su Linux (sezione 14): tutto verde |

## Il bug che la review non ha trovato

Durante la review Matteo ha trovato da solo un bug che nessuno dei nove subagenti aveva visto:
nella finestra *Create Pull Request*, scegliere un altro branch in *Into* lasciava solo la barra
del titolo e la X, fino al riavvio (A1). La causa è nel modo di usare egui, non nella logica:
`ui.close()` chiude il primo contenitore chiudibile sopra la `Ui`, e fuori dalla closure della
tendina quello è il corpo della finestra.

Perché la review non l'ha visto, e cosa cambia da questa review in poi (deciso con Matteo):

| Causa | Cambiamento |
| :--- | :--- |
| I revisori hanno letto il codice, non l'hanno usato: il nome `close()` promette di chiudere la tendina | Nuovo controllo *Percorsi dell'utente* nella skill `revisione-completa`: un subagente per finestra la usa davvero (fase 6) |
| Nessuno ha letto il sorgente di egui | Regola nella skill: quando l'effetto di una chiamata a una libreria decide il risultato, si legge il sorgente alla versione di `Cargo.lock` |
| I test e2e controllano lo stato, non lo schermo | `Driver::exercise_window`: usa ogni tendina e casella di una finestra e controlla che resti intera; test su 15 dialoghi e sulla finestra PR (fallisce sul codice di prima: 814 px e 19 widget diventano 51 px e 1) |
| La stessa classe di bug può essere altrove (328 chiamate) | `Ui::close` vietato in `clippy.toml`; tutte le chiamate passano da `popup::close`, che chiude solo un menu o un popup e nei test fallisce se non ce n'è uno |
| I revisori non potevano lanciare cargo mentre girava la suite | Nella skill: la baseline finisce prima che partano i revisori, che poi riproducono con test, ognuno nella sua cartella target |
| Bug sfuggiti dimenticati | Sezione *Escaped bugs* nella skill, usata come lista di controllo |

## 1. Baseline

Su Linux nativo (`omarchy`, i5-8400, Rust 1.99.1 di Arch), al commit `a5881d7`:

- `cargo fmt --all --check`: pulito.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: nessun avviso.
- clippy per `aarch64-apple-darwin` (`ctrlgit-core` e `ctrlgit-ui`): nessun avviso. Il Rust di
  Arch non ha il target: una toolchain rustup 1.99.1 isolata nello scratchpad.
- `cargo test --workspace --locked --no-fail-fast`: 1517 passati, 0 falliti, 13 ignorati, in
  61 secondi. Dopo i guardrail della review: 1519 passati (i 2 test nuovi), 0 falliti.

Su Windows la suite non è stata lanciata in questa review.

## 2. Riepilogo dei punti

Stato: **Riprodotto** · **Verificato sul codice** · **Dedotto** · **Non verificato**. *Ricontrollato*:
il punto riportato da un subagente è stato riletto sul codice (o riprodotto) da chi scrive.

### Alti

| # | Stato | Ricontrollato | Area | Punto |
| :--- | :--- | :--- | :--- | :--- |
| A1 | Riprodotto (test) | sì | PR | Scegliere un altro *Into* riduce la finestra *Create Pull Request* alla barra del titolo fino al riavvio (trovato da Matteo) — **corretto** nei guardrail |
| A2 | Riprodotto (lato git) | sì | PR | *Publish and Create* spinge sul branch dell'upstream anche con un altro nome: `feature` che segue `origin/main` fa `git push origin feature:main` |
| A3 | Verificato sul codice | sì | PR | Annullare il push di *Publish and Create* lascia la finestra in "Publishing…" per sempre, Esc e X ignorati |
| A4 | Verificato sul codice | sì (due revisori) | UI | Una cartella trascinata (e Ctrl+Tab / Ctrl+W) cambia repository sotto un dialogo distruttivo aperto: la conferma agisce sul repository nuovo |
| A5 | Riprodotto (git) | sì | Cestino | *Discard all* dell'Unstaged con il Cestino, durante un merge con conflitti: il file in conflitto già risolto a mano va nel Cestino e non torna, sparisce dal working tree |
| A6 | Riprodotto (git) | sì | Restore | *Restore This Version* senza conferma su un file che lo status non mostra (ignorato come `.env`, non tracciato con `showUntrackedFiles=no`, cambiato dopo l'ultimo refresh): sovrascritto e messo in stage |
| A7 | Riprodotto (`gh`) | sì | Sicurezza | Lo stato della CI manda `GH_ENTERPRISE_TOKEN` a qualunque host con "github" nel nome, via `gh auth token --hostname`, all'apertura del repository |
| A8 | Riprodotto (git) | sì | Sicurezza | Un remote chiamato `--upload-pack=…` esegue un comando al *Checkout* di una pull request (Bitbucket sempre, gli altri senza la loro CLI) |

### Medi

| # | Stato | Ricontrollato | Area | Punto |
| :--- | :--- | :--- | :--- | :--- |
| M1 | Verificato sul codice | no | Sicurezza | Token di github.com, gitlab.com, dev.azure.com in chiaro su HTTP con un remote `:80` / `:8080` |
| M2 | Dedotto | no | Sicurezza | `DISPLAY=:0` su Windows con OpenSSH 8.1: la passphrase ricordata risponde a un prompt keyboard-interactive del server che nomina `~/.ssh/…` |
| M3 | Verificato sul codice | no | PR | GitLab, MR da un fork già aperta (409): letta nel progetto del fork, o la prima MR di un altro fork |
| M4 | Verificato sul codice | sì | PR | Una lettura di una finestra PR chiusa finisce nella nuova (epoch ripartito da 0) |
| M5 | Verificato sul codice | no | PR | *Open on Web* usa il nome locale e ignora il fork (GitHub `owner:branch`, Azure) |
| M6 | Verificato sul codice | sì | CI | Cambiare scheda azzera pausa per rate limit, budget orario e cache della CI |
| M7 | Verificato sul codice | no | PR | Esc, *Cancel* e X buttano titolo e descrizione scritti, senza chiedere |
| M8 | Verificato sul codice | sì | Restore | Restore (da commit, branch, Compare) non passa dal Cestino, a differenza dei Discard |
| M9 | Riprodotto | sì | Line history | `git log -L` su un file con spazi: il path finisce con un TAB, *Restore/Save This Version* falliscono |
| M10 | Dedotto | no | Anteprima | L'anteprima di un rebase chiede Git 2.40 ma `merge-tree` accetta alberi da 2.44: su 2.40–2.43 (Ubuntu 24.04) fallisce sempre |
| M11 | Riprodotto (git) | sì | Sparse | Cartelle non ASCII del cono tra virgolette (`"caf\303\251"`): non spuntate, non si possono togliere |
| M12 | Riprodotto | sì | Speed-up | Commit-graph proposto per sempre in un clone shallow: git esce con 0 e non scrive nulla, CtrlGit dice di averlo scritto |
| M13 | Dedotto | no | Status | Con indice sparse lo status in process espande tutto l'indice a ogni refresh: cresce con il repository, non con il cono |
| M14 | Riprodotto (git) | no | Sparse | Sparse checkout non-cone senza `core.sparseCheckoutCone` letto come cone: *Apply* riscrive i pattern dell'utente senza avviso |
| M15 | Riprodotto | sì | Speed-up | *Stop* della manutenzione lascia `maintenance.auto=false`: niente più `gc --auto` |
| M16 | Verificato sul codice | sì | macOS | Cestino via Finder/`osascript` (permesso Automazione; migliaia di file superano `ARG_MAX`), non `NSFileManager` come dice il commento |
| M17 | Verificato sul codice | no | Windows | *Open in CtrlGit* sullo sfondo della radice di un'unità passa `D:"`: si apre l'ultimo repository senza dire nulla |
| M18 | Dedotto | no | Windows | Su una share di rete il file può essere eliminato per sempre mentre lo stato dice "in the Recycle Bin" |
| M19 | Verificato sul codice | sì | Cestino | Una cartella non tracciata va nel Cestino un file alla volta (50.000 voci per una cartella di build) |
| M20 | Verificato sul codice | no | Schede | Chiudere la scheda attiva verso una scheda ripristinata non ancora fidata: il repository chiuso resta a schermo, e con *Don't Open* torna al riavvio |
| M21 | Verificato sul codice | sì | Tastiera | Invio in un filtro della sidebar apre il diff del commit selezionato |
| M22 | Verificato sul codice | sì | Tastiera | La sidebar perde la tastiera quando la riga del cursore esce dalla vista: ↓ muove il grafo |
| M23 | Verificato sul codice | sì | Cestino | Se il Cestino rifiuta i file, l'errore non dice che si può spegnere l'opzione né offre un Discard senza Cestino |
| M24 | Verificato sul codice | no | UX | *Clean Up Branches…* solo nel menu del titolo della sezione *Branches* e nella palette |
| M25 | Verificato sul codice | sì | UX | *Search Code*: dopo Invio il campo riprende il focus, ↑/↓ non arrivano ai risultati (lo stesso in Range-Diff) |
| M26 | Riprodotto (test) | no | PR | Azure DevOps Server su http: *Open on Web* apre https; su una porta che non è 80/8080 la creazione fallisce con un errore TLS |
| M27 | Riprodotto (test) | no | PR | Ctrl+Tab / Ctrl+W / Ctrl+T con la finestra PR aperta cambiano repository e chiudono la finestra con il testo |
| M28 | Riprodotto (test) | no | PR | *Add Account…*, il rimedio che la finestra propone, la chiude e perde titolo e descrizione |
| M29 | Riprodotto (test) | no | Palette | "set upstream" + Invio esegue *Unset Upstream*: la ricerca non premia l'inizio di una parola |
| M30 | Riprodotto (test) | no | Range-Diff | Una revisione sbagliata mette nel riassunto l'uso di git (30 righe): campi e *Compare* fuori schermo |
| M31 | Riprodotto (test) | no | Search Code | Selezione sbagliata sulle righe indentate con TAB |
| M32 | Riprodotto (test) | no | Search Code | Dopo *Stop* dice "No line matches", o "N lines" come se fosse finita |
| M33 | Riprodotto (test) | no | Conflitti | Un merge con file ancora in conflitto, rifiutato da git, è detto "Stopped on 1 conflicted file" (anche dalla Conflict Preview, che lo offre durante un merge) |
| M34 | Riprodotto (test) | no | Layout | Search Code, Range-Diff e Conflict Preview escono da una finestra di 320 px |
| M35 | Riprodotto (test) | no | Sparse | Una cartella con `\` o `"` nel nome: git ne estrae un'altra, l'app dice che è fatto |
| M36 | Riprodotto (finestra vera) | sì | Commit box | Alla dimensione di avvio (1280×820) il pulsante *Commit* è tagliato a metà dalla barra di stato; su `7d6e648` era intero (una riga in più sopra il Summary) |
| M37 | Riprodotto (test) | no | Tastiera | Esc in *Search Code* e *Range-Diff* chiude anche quello che c'è dietro (il diff aperto, la ricerca del grafo, Settings): la catena dell'Esc non ha un ramo per le due finestre |
| M38 | Riprodotto (test) | no | Dialoghi | La risposta in background di *Preview Conflicts*, *Clean Up Branches* e *Manage Locally Ignored* sostituisce il dialogo aperto nel frattempo, con il testo scritto |

### Bassi

| # | Stato | Ricontrollato | Punto |
| :--- | :--- | :--- | :--- |
| B1 | Verificato sul codice | sì | Controllo aggiornamenti: un 401 con un token scaduto non riprova senza token |
| B2 | Verificato sul codice | no | Range-Diff con la versione precedente: base `main` locale anche se vecchio, commit di upstream mostrati come aggiunti |
| B3 | Riprodotto | no | Clone da un percorso locale o UNC: git ignora `--depth`/`--filter`, l'avviso è scartato, `promisor=true` |
| B4 | Verificato sul codice | sì | Fsmonitor e maintenance offerti prima che la salute sia letta: su Linux scrive `core.fsmonitor=true` |
| B5 | Verificato sul codice | sì | `git grep` e `git log -L` sovrascrivono le `GIT_CONFIG_*` del credential helper: in un clone parziale il fetch dei blob richiede le credenziali |
| B6 | Riprodotto | no | `USER_GUIDE.md:171`: *Find Lost Commits* non trova un branch cancellato con `-D` se il reflog di HEAD lo tiene |
| B7 | Verificato sul codice | no | Un argomento non UTF-8 (*Apri con* su Linux) manda in panic l'avvio (`std::env::args`) |
| B8 | Dedotto | no | Installer: togliere il task *explorermenu* in un aggiornamento lascia le chiavi |
| B9 | Verificato sul codice | no | Una cartella che non è un repository (cwd all'avvio) finisce nelle schede salvate: "Not reopened…" a ogni avvio |
| B10 | Verificato sul codice | sì | Palette: "Preferences: Cloud & Forge Accounts", la pagina è *Cloud & Forge Integrations*; cercando "CI" o "integrations" non si trova |
| B11 | Verificato sul codice | no | Tasti dell'editor di rebase (P/R/E/S/F/C/D/X) non nella pagina Shortcuts né nel README |
| B12 | Verificato sul codice | no | *Range-Diff with '<upstream>'* nel menu ma non nella palette |
| B13 | Verificato sul codice | no | Allow-list del test della palette (`ToggleCommitSignoff`, `ToggleCommitGpgSign`) senza motivo |
| B14 | Verificato sul codice | no | Percorso dalla palette senza e2e: `PreviewConflicts`, `CopyCommitLink`, `FetchFullHistory`, `EnableFsMonitor`, `WriteCommitGraph`, `ShowLineHistory` |
| B15 | Verificato sul codice | no | `CHANGELOG.md:46-47`: *Create Pull Request…* di Bitbucket "opens Bitbucket's own page", superato |
| B16 | Verificato sul codice | sì | *Sparse Checkout*: pulsanti *Turn Off / Cancel / Apply*, *Turn Off* senza conferma, *Cancel* senza "(Esc)" |
| B17 | Verificato sul codice | no | *Create Pull Request*: la lista *Into* non si naviga con le frecce; un template scelto sovrascrive la descrizione modificata |
| B18 | Verificato sul codice | no | *Conflict Preview*: "file(s)", "commit(s)" e due pulsanti senza un principale |
| B19 | Verificato sul codice | no | *Lost Commits*: il doppio clic su una voce non fa nulla |
| B20 | Verificato sul codice | no | Rami impilati spostati dal rebase: detto solo dopo, nella barra di stato |
| B21 | Non verificato | no | `core.fsmonitor` senza valore letto come spento (`inproc::fsmonitor_on`) |
| B22 | Non verificato | no | `maintenance.repo` confrontato con un percorso non canonico: aperto da un symlink, sembra senza manutenzione |
| B23 | Riprodotto (misura) | sì | Frame idle sul grafo +0,03 ms (0,32 → 0,35 ms, `bench_compare`), stabile su tre misure |
| B24 | Verificato sul codice | 3 su 15 | Documentazione: 15 punti (sezione 10) |
| B25 | Riprodotto (test) | no | Esc della palette aperta sopra un dialogo chiude anche il dialogo |
| B26 | Riprodotto (test) | no | Un commit perso riportato su un branch resta nella lista dei persi |
| B27 | Riprodotto (test) | no | *Clean Up Branches* esce dallo schermo in una finestra di 640×420 |
| B28 | Riprodotto (test) | no | *Clean Up* spunta un branch che `git branch -d` rifiuta (non merged nel suo upstream), e il motivo arriva troncato |
| B29 | Riprodotto (test) | no | Clone sparse in una cartella raggiunta da un symlink o una junction: la finestra delle cartelle non si apre |
| B30 | Riprodotto (test) | no | L'avviso di git sui file lasciati fuori dal cono è scartato |
| B31 | Riprodotto (test) | no | *Turn On Globally* con un valore locale contrario: dice acceso, il repository resta spento |
| B32 | Riprodotto (test) | no | Dopo un clone riuscito, il successivo riparte sparse/shallow/filtrato |
| B33 | Riprodotto (test) | no | Lista *Into* dopo Invio "mezza aperta" (primo Esc e primo clic persi); dopo un clic, Invio non sceglie più |
| B34 | Verificato sul codice | no | Finestra PR: *Template* senza nome accessibile; messaggio del server attaccato alla frase dopo; 404 con un percorso API relativo; "pull request" su GitLab |
| B35 | Riprodotto (test) | no | *Search Code* riaperta: il testo si accoda alla query di prima |
| B36 | Riprodotto (test) | no | *Search Code*: Invio a campo vuoto toglie il focus, i tasti dopo si perdono |
| B37 | Riprodotto (test) | no | *Search Code*: esattamente 20 000 righe sono dette troncate |
| B38 | Riprodotto (test) | no | Restore di una cartella da Compare con un rename: il menu dice 3 file, la conferma 4 |
| B39 | Riprodotto (test) | no | *Range-Diff*: l'interdiff di un'altra coppia si apre allo scorrimento della precedente, non dall'inizio |
| B40 | Verificato sul codice | no | *Range-Diff*: `request` ripartito da 0 per ogni finestra (la classe di M4) |
| B41 | Riprodotto (test) | sì | Un push annullato mentre controlla il nome del branch dice "'x' is not a valid local branch name" (trovato dal test di regressione di A3; corretto nella fase 3) |
| B42 | Riprodotto (1 volta su 2); poi non riprodotto | sì | Test instabile: `e2e_the_sidebar_steps_aside_while_two_commits_are_compared` è fallito una volta nella suite completa della fase 3 (clic su *Compare* subito dopo *Graph*: la scheda resta Graph); da solo passa 3 volte su 3, e la suite rilanciata passa. **Causa non trovata e fuori dal piano di correzione**; il 16/11/2026, a `54dc1db` su Linux, passa nella suite completa e 20 volte su 20 da solo: da tenere d'occhio, non chiuso |

## 3. Alti, nel dettaglio

### A1. La finestra *Create Pull Request* si riduce alla barra del titolo

**Dove**: `crates/ctrlgit-ui/src/modals/create_pull_request.rs:836` (prima della correzione).

**Cosa succede**: dopo la scelta di *Into*, `ui.close()` era chiamato sulla `Ui` del corpo della
finestra, fuori dalla closure di `show_ui`. In egui 0.37 chiude il primo genitore chiudibile, il
`Collapsible` della `Window` (`collapsing_header.rs:182-233`). La finestra è `.collapsible(false)`
e ha un id fisso: resta chiusa anche riaperta, fino al riavvio. Tutti i servizi, ogni cambio di
base, con un clic o con Invio.

**Riproduzione**: `e2e_the_pull_request_window_stays_whole_while_its_controls_are_used` sul codice
di prima: "lost its contents after using `Into`: 51 px high with 1 widgets, was 814 px with 19".

**Correzione** (fatta): la tendina si chiude da dentro; `Ui::close` vietato in `clippy.toml`, tutte
le 328 chiamate passano da `popup::close`.

### A2. *Publish and Create* spinge sul branch dell'upstream

**Dove**: `crates/ctrlgit-ui/src/app/create_pull_request.rs:46-48` (la testa prende
`upstream.branch`), `crates/ctrlgit-ui/src/modals/create_pull_request.rs:89-106`
(`HeadBranch::push`).

**Cosa succede**: la testa della PR è `@{upstream}`, non `@{push}`. Un branch `Ahead` il cui
upstream ha un altro nome viene spinto con `git push <remote> refs/heads/feature:refs/heads/<upstream>`,
senza dire dove. Il Push normale e git con `push.default=simple` lo rifiutano.

**Riproduzione**: `git checkout -b feature upstream/main`, un commit, *Create Pull Request…*,
*Publish and Create*: con permessi di scrittura il commit arriva su `main` del progetto senza
review (riprodotto lato git dal subagente; codice riletto).

**Correzione proposta**: testa e remote da `@{push}`; se l'upstream ha un altro nome, o è la base,
pubblicare come `<push-remote>/<nome-locale>` con `-u` (come GitHub Desktop), oppure bloccare
dicendo il branch di destinazione.

**Test di regressione**: e2e con `feature` che segue `origin/main` e un commit avanti: `main` del
bare non si muove.

### A3. Annullare il push lascia la finestra bloccata

**Dove**: `crates/ctrlgit-ui/src/app/messages.rs:689-704`: un risultato annullato fa `continue`
prima della riga 720 che chiama `create_pr_published`.

**Cosa succede**: la fase resta `Publishing` (busy): Esc e X ignorati, *Cancel* annulla un lavoro
che non c'è più. La finestra resta aperta finché non si cambia repository.

**Correzione proposta**: nel ramo dell'annullamento, inoltrare il risultato alla finestra quando
l'etichetta è `PUBLISH_FOR_PULL_REQUEST`. **Test**: hook `pre-push` lento, *Cancel* in
`Publishing`, la fase torna `Editing`.

### A4. Un repository nuovo sotto un dialogo distruttivo

**Dove**: `crates/ctrlgit-ui/src/app/messages.rs:27` (`open_dropped_folders` a ogni frame, anche
con un dialogo), `app/repo_tabs.rs:354-406` e `147`; `app/shortcuts.rs:126-156` (Ctrl+Tab/Ctrl+W
fermati solo da `typing`); `DestructiveConfirm` non ricorda il repository (`app.rs:2926`).

**Cosa succede**: con *Discard All Changes* in attesa di conferma, una cartella trascinata (o
Ctrl+Tab) apre un repository già fidato nella sessione; il dialogo resta, e la conferma scarta le
modifiche del repository nuovo. Lo stesso per *Delete branches* e *Restore files*. Trovato da due
revisori in modo indipendente.

**Correzione proposta**: drop e cambi di scheda fermi finché c'è un dialogo (la condizione
`nothing_on_top`); `DestructiveConfirm` porta il `repo_root` della domanda e rifiuta se è cambiato.

### A5. *Discard all* durante un conflitto butta il file risolto

**Dove**: `crates/ctrlgit-core/src/ops/index.rs:305` (`changed_files(root, None, ".")`, che
include i path unmerged) e `:334` (`restore --worktree --ignore-unmerged`).

**Cosa succede**: con il Cestino attivo, tutto ciò che `git diff --name-only --diff-filter=d`
elenca va nel Cestino prima di git, compresi i file in conflitto; poi `restore --ignore-unmerged`
non li rimette. La risoluzione fatta a mano resta solo nel Cestino e il file manca dal working
tree, con lo status ancora `UU`. Regressione del commit del Cestino (6bef901).

**Riproduzione**: merge con conflitto su `f`, `f` risolto a mano, `other` modificato: la lista è
`f, f, other` (riprodotto).

**Correzione proposta**: togliere i path unmerged dalla lista. **Test**: in
`tests/discard_to_trash.rs`, un merge con conflitto.

### A6. Restore senza conferma di un file che lo status non mostra

**Dove**: `crates/ctrlgit-ui/src/app/restore_file.rs:39-64`; `crates/ctrlgit-core/src/ops/restore.rs:44-90`.

**Cosa succede**: la conferma si chiede solo se il path è nello snapshot dello status. Un file
ignorato, uno non tracciato con `status.showUntrackedFiles=no`, o uno salvato dopo l'ultimo
refresh vengono sovrascritti da `git restore --source --staged --worktree` senza domanda, e il
file resta in stage, pronto per il commit.

**Riproduzione**: `.env` tracciato in un vecchio commit e poi ignorato; contenuto locale nuovo;
*Restore This Version* dal vecchio commit: il contenuto locale è perso e `.env` è in stage
(riprodotto lato git).

**Correzione proposta**: decidere nel job: un `git status --porcelain -z --ignored
--untracked-files=all -- :(literal)<path>` prima del restore, e la conferma se il file esiste e
differisce; con il Cestino, la copia corrente nel Cestino (M8).

### A7. Il token d'ambiente di GitHub a qualunque host

**Dove**: `crates/ctrlgit-core/src/ci_status.rs:974-996` (`gh_cli_token`), `:1009` (`ci_token`).

**Cosa succede**: `get_saved_forge_token` dà `GH_ENTERPRISE_TOKEN` solo al server configurato. Se
non trova nulla, `ci_token` chiede a `gh auth token --hostname <host del remote>`, e `gh`
restituisce `GH_ENTERPRISE_TOKEN` per qualsiasi host non github.com. Un remote
`https://github.evil.example/a/b` riceve `Authorization: Bearer <token>` all'apertura del
repository, senza controllo di fiducia (lo stato della CI è attivo di default).

**Riproduzione**: `GH_ENTERPRISE_TOKEN=X gh auth token --hostname github.evil.example` stampa `X`
(gh 2.103.3).

**Correzione proposta**: in `gh_cli_token`, `env_remove` di `GH_TOKEN`, `GITHUB_TOKEN`,
`GH_ENTERPRISE_TOKEN`, `GITHUB_ENTERPRISE_TOKEN`, `GH_HOST`. **Test**: un `gh` finto che stampa
la variabile.

### A8. Un comando eseguito dal nome di un remote

**Dove**: `crates/ctrlgit-core/src/forge.rs:2102-2150` (`checkout_pull_request_with_git`, `git
fetch <remote_name> <refspec>` senza `not_an_option`); il nome viene da `detect_repo_forge_info`.

**Cosa succede**: `[remote "--upload-pack=touch X;"]` con un URL di bitbucket.org diventa `git
fetch --upload-pack=… <refspec>`: git prende il refspec per un percorso locale e lancia il
comando. Il controllo di fiducia non conta una sezione `remote` come comando. La funzione c'era
prima di questa review, ma Bitbucket, arrivato ora, ci passa sempre.

**Correzione proposta**: `not_an_option(&remote_name, "remote")` qui e in `fetch_into_branch`;
`detect_repo_forge_info` salta i nomi con `-`; `trust::runs_a_command` conta `remote.-*`.

## 4. Medi e bassi: correzioni proposte

Ogni punto ha file e riga nelle tabelle sopra e nei rapporti dei subagenti; qui la correzione.

| # | Dove | Correzione proposta |
| :--- | :--- | :--- |
| M1 | `forge.rs:440,907,947`; `config.rs:398` | API https fisse per i servizi cloud, token solo se schema e porta corrispondono all'account |
| M2 | `askpass.rs:170,782-787` | `passphrase_key` rifiuta le chiavi che iniziano con `~`; niente risposta automatica con ssh < 8.4 |
| M3 | `forge/create_pr.rs:602-631` | iid letto nel progetto di destinazione; ripiego filtrato per `source_project_id` |
| M4 | `modals/create_pull_request.rs:216,260`; `app/create_pull_request.rs:160,203` | contatore di epoch nell'app, non nella finestra |
| M5 | `app/create_pull_request.rs:287-294`; `app.rs:3423-3462` | URL con il branch remoto e il fork (`owner:branch`, `sourceRepositoryId`) |
| M6 | `ci_status.rs:1087-1097` | pausa e budget per `(servizio, host)`; piccola LRU di cache per repository |
| M7 | `modals/create_pull_request.rs:433,464,754` | con testo modificato, chiedere; o tenere la finestra per lo stesso head |
| M8 | `ops/restore.rs` | con il Cestino attivo, i file con modifiche nel Cestino prima del restore; il dialogo usa `undo_note()` |
| M9 | `ops/line_history.rs` (`diff_paths`) | togliere il TAB finale e le virgolette C |
| M10 | `ops/preview.rs:12` | `MERGE_TREE_TREES_GIT = (2, 44)` |
| M11 | `ops/sparse.rs:50` | `-c core.quotePath=false sparse-checkout list` |
| M12 | `ops/speedups.rs:136,402` | non proporlo con `shallow`; errore se il file non c'è dopo la scrittura |
| M13 | `git/inproc.rs:1519,1607`; `repo.rs:1118` | `status_choice` anche con indice sparse; controllo intent-to-add prima dell'espansione; misurare prima con 1–2 milioni di file |
| M14 | `ops/sparse.rs:45-47` | chiave assente = non-cone |
| M15 | `ops/speedups.rs:334` | dopo `unregister`, togliere `maintenance.auto=false` e `strategy=incremental` scritti da `start` |
| M16 | `trash.rs:63` | `TrashContext` con `DeleteMethod::NsFileManager` su macOS |
| M17 | `packaging/windows/ctrlgit.iss`; `main.rs:56` | `"` finale → `\` su Windows; un percorso dato che non esiste lo dice |
| M18 | `trash.rs:55-66` | per un percorso di rete dire prima che il Cestino non c'è |
| M19 | `ops/index.rs` (`untracked_files`) | `ls-files -o --directory`, i repository annidati esclusi |
| M20 | `app/repo_tabs.rs:71-97,492-545` | azzerare la vista finché il prossimo non è aperto; salvare le schede subito |
| M21 | `graph/canvas.rs:2317-2356`; `toolbar.rs:325` | la tastiera libera letta a inizio frame, o il filtro consuma Invio |
| M22 | `sidebar/keys.rs:51-67` | una riga del cursore saltata perché fuori vista conta come vista |
| M23 | `ops/index.rs:436-441` | l'errore dice l'impostazione, o *Discard Without the Bin…* con conferma; `Preferences: Confirmations` |
| M24 | `sidebar/mod.rs:1891-1899` | voce nel menu *Repository* e nel menu di un branch locale |
| M25 | `modals/code_search.rs:279-301`; `range_diff.rs:180` | ↓ dal campo passa ai risultati |
| B1 | `update_check.rs:56-59` | con un 401 e un token, riprovare senza |
| B2 | `app/range_diff.rs:19-41` | base: il più recente fra main locale e remoto, o `merge-base` |
| B3 | `ops/clone.rs:200`; `messages.rs:835` | `file://` davanti a un percorso con depth/filter, o mostrare i `warning:` |
| B4 | `actions.rs:802-804`; `large_repo.rs:124-138` | non disponibili finché la salute non è letta |
| B5 | `ops/grep.rs:73`; `ops/line_history.rs:55` | aggiungere le chiavi dopo quelle già presenti, o `-c` |
| B6 | `USER_GUIDE.md:171` | dire *Reflog* sotto HEAD |
| B7 | `main.rs:56` | `args_os()` |
| B8 | `ctrlgit.iss` | `deletekey` con `Tasks: not explorermenu` |
| B9 | `app.rs:1011-1031` | `config.open_repo_tabs` già filtrato |
| B10 | `command_palette.rs:466` | "Preferences: Cloud & Forge Integrations (Accounts, CI Status, Links)" |
| B11 | `rebase_editor.rs:396,477` | riga nella pagina Shortcuts e nel README |
| B12 | `branch_menu.rs:1072` | comando di palette con l'upstream |
| B13 | `command_palette.rs:1645` | togliere i due toggle o motivarli |
| B14 | `e2e_tests/` | un e2e per comando, o uno su tutti con `execute_palette_command` |
| B15 | `CHANGELOG.md:46-47` | "creates it in the app; *Open on Web* opens Bitbucket's own page" |
| B16 | `sparse_checkout.rs:425-460` | *Cancel (Esc)* a sinistra, *Turn Off…* con conferma |
| B17 | `create_pull_request.rs:615,808-820` | frecce nella lista; un template su testo modificato chiede |
| B18 | `conflict_preview.rs:78,114,132,153` | plurali veri; *Merge* principale |
| B19 | `reflog_view.rs:835-838` | aprire il dettaglio o dire perché no |
| B20 | `actions.rs:574-584` | dire prima quali branch si spostano |
| B21, B22 | `git/inproc.rs`; `ops/speedups.rs` | da verificare prima di correggere |
| B23 | grafo, frame idle | analizzato nella fase 7: la logica del frame costa 5 µs, il disegno 255 µs; i 0,04 ms in più sono il disegno degli elementi aggiunti (icone del commit box, indicatore dei lavori, segni della CI), nessun lavoro per frame nuovo: accettato |
| B24 | sezione 10 | correggere i documenti |
| M26 | `forge.rs:416,558,947` | per Azure DevOps Server usare `server.base` con lo schema, come gli altri self-hosted |
| M27 | `app/shortcuts.rs:127` | Ctrl+Tab / Ctrl+W / Ctrl+T fermi con una finestra modale aperta (`nothing_on_top`) — con A4 |
| M28 | `app/create_pull_request.rs:302-305` | sospendere la finestra e riaprirla all'uscita da Settings |
| M29 | `ctrlgit-core/src/fuzzy.rs:135-157` | bonus a un match che inizia a inizio parola; test con *Set* / *Unset Upstream* |
| M30 | `modals/range_diff.rs:106,170` | solo la prima riga `fatal:`/`error:`, il resto nel tooltip; `rev-parse --verify` prima |
| M31 | `modals/code_search.rs:112-121` | colonne di `git grep` (byte grezzi) convertite nel testo con i TAB espansi |
| M32 | `app/code_search.rs:120-126` | `stopped` nel modal: "Stopped: N lines in M files so far" |
| M33 | `app/conflicts.rs:702-722`; `app/conflict_preview.rs:149-163` | escludere "not possible because you have unmerged files"; nella preview, Merge e Rebase non disponibili durante un'operazione |
| M34 | `code_search.rs:189`; `range_diff.rs:106`; Conflict Preview | larghezza minima `screen - margin`, campi a capo sotto i 600 px |
| M35 | `ops/sparse.rs:94,118-123` | non toccare i nomi da `ls-tree`; righe di `--stdin` quotate C-style; `list` de-quotata |
| M36 | `inspector/mod.rs` (commit box) | la riga di Amend / AI Generate dove era, o il pulsante sempre in vista; e2e a 1280×820 che lo vede intero |
| M37 | `app/shortcuts.rs:363-430` | rami per `code_search` e `range_diff` nella catena dell'Esc, come `create_pr` |
| M38 | `app/conflict_preview.rs:208`; `app/branch_tools.rs:352`; `app/actions.rs:1330`; `app/coauthors.rs:25-27` | aprire il dialogo solo se non ce n'è un altro; altrimenti dirlo nella barra di stato |
| B25 | `app/shortcuts.rs:182-192,364-367` | palette non apribile sopra un dialogo, o il suo Esc consumato |
| B26 | `app/reflog_view.rs:963-966` | togliere la riga del commit riportato, come *Restore to Stash List* |
| B27 | `app/branch_tools.rs:197-201` | altezza della lista legata allo spazio disponibile |
| B28 | `ops/branch.rs:458-469,557-561` | merged anche nell'upstream, come `git branch -d`; motivo completo |
| B29 | `app.rs:4482`; `app/large_repo.rs:29-81` | target del clone canonicalizzato |
| B30 | `ops/sparse.rs:118-125` | restituire lo stderr e mostrare "left despite sparse patterns" con `reapply` |
| B31 | `settings/large_repos.rs:201-240` | leggere lo scope e dire che il repository lo sovrascrive; *Use the global value* |
| B32 | `modals/clone_repo.rs:203-212` | `filter`, `sparse`, `shallow` ai default dopo un clone riuscito |
| B33 | `modals/create_pull_request.rs:808-846` | Invio letto con `has_focus` + `consume_key` prima di `request_focus`; popup chiuso per id |
| B34 | `modals/create_pull_request.rs:601`; `hosting/mod.rs:677,684`; `forge/create_pr.rs:168,364,375` | nome accessibile, punto dopo il messaggio del server, URL assoluto, "merge request" su GitLab |
| B35 | `app/code_search.rs:89`; `modals/code_search.rs:254` | selezionare la query ripristinata |
| B36 | `modals/code_search.rs:278-283` | riprendere il focus anche con la query vuota |
| B37 | `ops/grep.rs:87` | troncato solo se arriva la riga oltre il limite |
| B38 | restore da Compare | contare i file, non i path di un rename |
| B39 | `modals/range_diff.rs:68,331` | offset dell'interdiff a 0 quando cambia la coppia |
| B40 | `app/range_diff.rs:44-49` | contatore delle richieste nell'app, con M4 |

## 5. Percorsi dell'utente

Quattro subagenti hanno usato le funzioni nuove con test e2e headless che guidano tutta l'app, in
file esplorativi separati (`e2e_tests/flows_a.rs` … `flows_d.rs`, compilati solo con il loro
`--cfg`), confrontando ciò che l'app mostra con l'output di git.

| Percorso | Test | Falliti | Punti |
| :--- | :--- | :--- | :--- |
| A. *Create Pull Request* su GitHub Enterprise, GitLab (anche da fork), Bitbucket DC, Azure DevOps Server | 10 | 6 | M26, M27, M28, B33, B34 |
| B. *Search Code*, *Range-Diff*, *Line History*, *Preview Conflicts*, first-parent | 15 | 8 | M30–M34, B35–B37 |
| C. Sparse Checkout, opzioni del clone, *Settings → Large Repositories*, speed-up | 11 | 6 | M35, B29–B32 |
| D. *Clean Up*, upstream, restore, commit persi, commit box, palette, schede, drop | 11 | 4 | M29, B25–B28, B38 |

Ogni test fallito riproduce un punto; nessuno è stato rilanciato fino al verde. I servizi cloud
(github.com, gitlab.com, Bitbucket Cloud, dev.azure.com) hanno l'host scritto nel codice e non si
simulano su 127.0.0.1: sono stati provati i self-hosted, che passano per le stesse funzioni.

Quello che ha retto, confrontato con git: risultati di `git grep` per ogni opzione, coppie di
`git range-diff`, `git log -L` attraverso un rename, file di `merge-tree` e punto di arresto del
rebase, `git log --first-parent`; Sparse Checkout su 308 cartelle (finestra sempre intera),
cartelle annidate e con spazi, non-cone fatto a mano; sei combinazioni di clone; restore con nomi
difficili e rename; template con CRLF; schede ripristinate con una cartella sparita; ogni errore
HTTP della finestra PR detto nella finestra con il testo conservato.

Da questo controllo è venuta la metà dei punti nuovi di questa review, tutti con un test che li
riproduce: la lettura del codice non li aveva visti.

## 6. Passata avversaria

Un subagente su un altro modello (Fable) ha avuto la lista di tutti i punti trovati e il compito
di cercare solo ciò che mancava, leggendo il sorgente di egui e scrivendo test e2e
(`flows_e.rs`). Ha trovato M37, M38 e B39 (riprodotti) e B40. Ha cercato senza trovare nulla:
`Popup::is_any_open` e i tooltip, il guardrail `popup::close`, collisioni di id tra finestre e
liste, `request_focus` ripetuto, risposte di un altro repository, restore fuori dal cono sparse,
`update-ref` con fixup e reword, amend con co-autori e storico dei messaggi.

Come deciso con Matteo prima della prova ("se trova qualcosa di sensato e impattante la mettiamo
dentro di default"), è ora un controllo fisso della skill `revisione-completa`.

## 7. I test di questa review

I test esplorativi dei percorsi e della passata avversaria (47 + 5) sono in
`docs/reviews/CODE_REVIEW_2026-11-16_tests/` (`flows_a.rs` … `flows_e.rs`), fuori dal crate: ogni
fase di correzione prende il test del suo punto come test di regressione, dentro `e2e_tests/`.

## 8. Finestra vera

Su Xvfb (1600×1000, senza window manager), build release, `CTRLGIT_CONFIG_DIR` in una cartella
di prova, repository usa e getta. Alla dimensione di avvio (1280×820) il pulsante del commit box
è tagliato a metà (M36): con l'app di `7d6e648`, stesso repository e stessa dimensione, era
intero. *Search Code* aperta dalla palette trova e seleziona come `git grep`. Le altre finestre
nuove sono state provate dai test dei percorsi, anche a 800×500 e 640×420.

## 9. Prestazioni

Benchmark in release su questa macchina, `7d6e648` contro `a5881d7`, stessi repository generati
da `scripts/bench_repos.py` (config isolata). I numeri della review precedente sono di Windows e
non si confrontano con questi.

| Misura | `7d6e648` | `a5881d7` |
| :--- | :--- | :--- |
| Compare, 5 000 file: scroll / salto fino alla diff / tutti i file | 0,63–0,66 / 4,42 / 1,22 ms | 0,65 / 4,49 / 1,23 ms |
| Compare: idle sul grafo (tre misure) | 0,31–0,32 ms | 0,35–0,36 ms |
| Compare: memoria dopo l'uscita | 11,5 MB | 11,6 MB |
| grafo da 30 000 commit: idle / scroll / fino alla fine | 0,85 / 1,06 ms / 494 ms | 0,91 / 1,10 ms / 506 ms |
| refresh completo / tick / status (5 000 modifiche) | 80,9 / 70,6 / 61,2 ms | 81,3 / 68,7 / 57,8 ms |
| diff da 100k righe: idle / scroll (unificata) | 1,11 / 1,59 ms | 1,12 / 1,63 ms |
| Ctrl+F nella diff da 100k righe (mediana) | 8,43 ms | 8,08 ms |
| conflitto da 20 000 righe: idle / scroll / Take all | 3,01 / 3,42 / 20,0 ms | 2,64 / 2,78 / 21,1 ms |
| processi git per apertura di un conflitto / probe di config | 0 / 7 | 0 / 7 |
| memoria alla fine di `bench_workflows` | 32,3 MB | 33,1 MB |
| status di un checkout sparse (`bench_status`) | — | 26,9 ms in process, 0 processi (`git status`: 40,7 ms) |

Tutto nel rumore (±5%), tranne il frame idle sul grafo di `bench_compare` (B23), più lento di
0,03 ms in tre misure. Il conflitto da 20 000 righe è più veloce.

## 10. Documentazione

| # | Documento | Cosa non torna |
| :--- | :--- | :--- |
| 1 | `README.md:391` | `ctrlgit.pull.rebase`, chiave rimossa: ora `ctrlgit.pull.mode` (ricontrollato) |
| 2 | `README.md:395` | `ctrlgit.submodules.updateOnCheckout: true`: ora `updateAfterCheckout`, default `false` (ricontrollato) |
| 3 | `README.md:166` | `icons.rs` "Codicons": ora il font Phosphor |
| 4 | `README.md:236` | *Back Navigation* senza il contesto Diff |
| 5 | `README.md:165-171` | `theme.rs` "VS Code Dark+ palette": i temi sono 13 |
| 6 | `USER_GUIDE.md:412` | "Return to Main Repo": la voce è "↖ Return to <repo>" (ricontrollato) |
| 7 | `USER_GUIDE.md:657` | `Codicon::ChevronUp/Down`, nomi interni |
| 8 | `USER_GUIDE.md:594` | "Clone Repository..." invece di "…" |
| 9–15 | `ARCHITECTURE.md:25-167` | alberi indietro: mancano `autolinks`, `trash`, `update_check`, `forge/`, sei moduli di `ops/`, quindici di `app/`, `keys.rs`, `ci_marks.rs`, `worker.rs`, quattro finestre di `modals/`, `settings/large_repos.rs` |

Il CHANGELOG torna con il codice, a parte B15.

## 11. Cosa non si è potuto controllare

- Windows: la suite, M17 (`%V` sulla radice), M18 (share di rete), M2 (OpenSSH 8.1), B8
  (installer); l'antivirus aziendale.
- macOS a run time: M16 (permesso Automazione, firma ad hoc dopo un aggiornamento).
- Git 2.40–2.43 per M10; un monorepo da milioni di file per M13.
- Account veri dei servizi: le prove usano server finti su 127.0.0.1.

## 12. Piano di correzione

Una fase = un commit, preceduto dalla skill `verify`. La fase 0 è il lavoro sul metodo deciso
durante la review.

| Fase | Contenuto | Stato |
| :--- | :--- | :--- |
| 0 | Guardrail: `Ui::close` vietato, `popup::close`, `exercise_window` e i due test, A1, skill `revisione-completa` | fatta |
| 1 | Sicurezza: A7, A8, M1, M2 | fatta |
| 2 | Perdita di lavoro: A4 e M27 (scorciatoie e drop sotto un dialogo), A5, A6, M8, M19 | fatta |
| 3 | Create Pull Request: A2, A3, M3, M4, M5, M7, M26, M28, B17, B33, B34, e B41 trovato correggendo | fatta |
| 4 | Repository enormi: M11, M12, M13 (misurato: 299 → 19 ms con 600 000 file), M14, M15, M35, B3, B4, B21, B22, B29–B32 | fatta |
| 5 | Piattaforme e Cestino: M16, M17, M18, M23, B7, B8 | fatta (codice Windows controllato con clippy `x86_64-pc-windows-msvc`, provato solo su Linux) |
| 6 | Tastiera, schede e dialoghi: M36, M37, M38, M20, M21, M22, M24, M25, M29, M30, M34, B9, B16, B18, B19, B20, B25, B27, B35, B36, B39, B40 | fatta; B20 rimandato alla ROADMAP |
| 7 | Git, rete e CI: M6, M9, M10 (2.44: patch di gennaio 2024, fine verificata in rete), M31, M32, M33, B1, B2, B5, B23, B26, B28, B37 | fatta |
| 8 | Completezza e documentazione: B6, B10–B15, B24, B38 | fatta (B38 resta: il conteggio del menu non conta i due nomi di un rename) |

## 13. Da verificare su Windows

Matteo passa tutto su Windows alla fine delle fasi. Ogni fase aggiunge qui ciò che su Linux non si
è potuto provare. Spuntare a mano, con il risultato.

| # | Fase | Cosa provare | Esito |
| :--- | :--- | :--- | :--- |
| W1 | tutte | La suite completa (`cargo test --workspace --locked --no-fail-fast`) e clippy sul branch | **2 falliti su 1524** (14 ignorati), solo nei test: `large_repos` crea una cartella `q"x` (`"` non è ammesso su Windows, os error 123); `restore_file` (E1) si aspetta `SECRET=old\n` ma il repository del test non fissa `core.autocrlf` e riceve `\r\n`. fmt e clippy `-D warnings` puliti. **Corretti** (`q"x` solo su Unix, `core.autocrlf false` nel test). Le esecuzioni successive hanno mostrato tre test instabili sotto carico, corretti anche loro: in `restore_file` E1 lasciava acceso il flag globale del Cestino (un processo git in più per il test che li conta: ora un lock e il flag spento alla fine); il Cestino finto dei test era `ctrlgit-trash-<pid>` e Windows riusa i PID (69 cartelle rimaste in `%TEMP%`: ora anche l'ora di avvio nel nome); *Create Pull Request* fotografava i testi prima che il refresh finisse. Passaggio finale: **1525 passati, 0 falliti, 14 ignorati**; fmt e clippy `-D warnings` puliti |
| W2 | 0 | Le finestre nuove nella finestra vera, alla dimensione di avvio, a 125% e 150% di scala: nessuna si riduce o esce dallo schermo | Parziale, con lo zoom dell'app al 100/125/150% (schermo al 100%, la scala di Windows non è stata cambiata). Preview Conflicts, Settings, palette e Create Pull Request restano nella finestra; a 150% con la finestra larga 800 px i pannelli si sovrappongono (inspector tagliato sui due lati) e in Settings il testo a destra è tagliato |
| W3 | 1 | Lo stato della CI con `gh.exe` installato e `GH_ENTERPRISE_TOKEN` impostato su un repository con remote `github.<altro>`: nessuna richiesta con il token (il test con un `gh` finto gira solo su Unix) | OK: `gh` (finto, `.cmd`) riceve l'ambiente senza `GH_*`/`GITHUB_*`; la richiesta porta solo il token che `gh` tiene per quel server. Con il `gh.exe` vero: nessun token |
| W4 | 1 | M2 con l'OpenSSH 8.1 di Windows 10, se c'è una macchina: un prompt del server con `~/.ssh/…` non riceve la passphrase ricordata | Non provato: nessuna macchina con Windows 10 / OpenSSH 8.1 |
| W5 | 2 | *Discard all* con una cartella non tracciata grande (una `build/` di migliaia di file): un solo elemento nel Cestino, tempo con l'antivirus | OK: 5 000 file non tracciati in una cartella → 2 elementi nel Cestino (la cartella e `a.txt`), 2,0 s con Defender |
| W6 | 2 | Restore di un `.env` ignorato da un commit: conferma, poi la versione locale nel Cestino | OK: `uncommitted_paths` segnala il `.env` (l'app chiede), la versione locale va nel Cestino, il file torna come nel commit |
| W7 | 2 | Trascinare una cartella da Explorer con un dialogo aperto: niente cambio di repository, messaggio nella barra di stato | Non provato: Explorer è concesso al computer-use senza trascinamento |
| W8 | — | M17: *Open in CtrlGit* sullo sfondo della radice di un'unità (`subst R: …`) | Vedi W17 |
| W9 | — | M18: discard su una share di rete (`\\server\share`): Cestino o eliminazione, e cosa dice l'app | Vedi W16 |
| W10 | — | B8: installer, togliere il task *explorermenu* in un aggiornamento | Non provato: non si aggiorna l'installazione vera di Matteo |
| W11 | 3 | *Create Pull Request* verso un Azure DevOps Server vero (http e https, porta propria): proposta, creazione, *Open on Web* | Non provato: nessun Azure DevOps Server |
| W12 | 3 | *Publish and Create* da un branch creato da `origin/main`, e *Cancel* durante il push con l'antivirus (il push lento) | Parziale: il 16/11/2026 Matteo ha provato su Linux la creazione di una PR su GitHub e di una MR su GitLab veri, e funzionano; i due casi (da `origin/main`, *Cancel* durante il push) e l'antivirus non sono stati dichiarati provati |
| W13 | 4 | Clone shallow o parziale da una share (`\\server\repos\big.git`): `file://` costruito bene, il clone è shallow | OK: `\\localhost\D$\…\big.git` e `\\<host>\D$\…` diventano `file://<host>/D$/…`; clone `--depth=1` shallow, 1 commit |
| W14 | 4 | `bench_status` con indice sparse grande sotto l'antivirus: `git status` scelto, tempi | OK: 500 000 file, indice sparse (20 049 voci): il refresh sceglie `git status` (0,9 processi per refresh), 100 ms di mediana; in process 244 ms (Defender, non l'antivirus aziendale) |
| W15 | 4 | *Stop for This Repository* (manutenzione) con Task Scheduler: `maintenance.auto` tolto | Non provato: registra attività nell'Utilità di pianificazione, da chiedere a Matteo |
| W16 | 5 | M18: discard su un'unità di rete mappata e su `\\server\share`: si ferma e lo dice, niente eliminato | OK: su `\\localhost\D$\…` e su un'unità mappata discard all e discard di file si fermano prima di git: niente eliminato, Cestino invariato, il messaggio dice quale impostazione togliere. Senza `safe.directory` git rifiuta prima il repository di rete (*dubious ownership*) |
| W17 | 5 | M17: *Open in CtrlGit* sullo sfondo della radice di un'unità (`subst R: …`) apre quel repository | OK: con la riga di comando esatta di Explorer (`"…\ctrlgit.exe" "R:\"`, unità `subst`) apre il repository alla radice dell'unità; anche `"R:\sottocartella"` |
| W18 | 5 | B8: aggiornamento dell'installer togliendo *Open in CtrlGit*: le voci di Explorer spariscono | Non provato: come W10 |
| W19 | 5 | M16 (macOS, se c'è un Mac): discard nel Cestino senza il dialogo Automazione, anche con migliaia di file | Non provato: nessun Mac |
| W20 | 6 | Il commit box alla dimensione di avvio e a 125%/150% di scala: pulsante *Commit* intero | **125% OK, 150% no**: alla dimensione di avvio, con lo zoom dell'app a 150%, il pulsante *Commit* è tagliato in basso dalla barra di stato (M36 a quella scala). Causa: la lista dei file lasciava 10 punti per separatore e spaziature, che ne prendono 14; il test di M36 confrontava con il pulsante *Git Console* e non con il bordo della barra, e non lo vedeva. **Corretto**: il commit box misura tutto lo spazio che prende sotto la lista; il test e2e prova 100/125/150% contro il bordo vero della barra. Nella finestra vera a 150%: intero |
| W21 | 6 | Finestre e dialoghi in una finestra stretta (meno di 500 px) e bassa: niente fuori schermo | 800×500 (il minimo): dialoghi interi. Sotto il minimo (400×300, ottenibile solo con `MoveWindow`: il trascinamento lo rispetta) *Conflict Preview* esce in alto e in basso, pulsanti compresi |
| W22 | 7 | *Preview Conflicts* di un rebase con il git di Windows installato (versione ≥ 2.44): passo per passo | OK con git 2.56: il test del core (3 commit, fermo al secondo) passa; nella finestra, merge con 1 conflitto e rebase fermo al commit 1 di 1 su `a.txt` |
| W23 | 7 | Due schede su GitHub senza token: cambiare scheda non riapre le letture della CI | Non riproducibile senza token: CtrlGit legge la password di github.com dal portachiavi. Con il token, tornando sulla prima scheda la CI dello stesso commit viene riletta dopo 9 s (tornando sulla seconda no). Causa: alla prima apertura di una scheda, per un frame il repository non è caricato, la CI risulta spenta e `cache.clear()` cancellava anche gli stati delle altre schede. **Corretto**: si cancella solo con l'impostazione spenta, altrimenti si ferma solo la lettura in corso; test e2e nuovo. Nella finestra vera, 3 cambi di scheda: nessuna rilettura della CI, solo delle pull request |

**Passata su Windows del 24/11/2026** (main `9208f8b`, correzioni in `e0bbb40`; Windows 11, git
2.56.0.windows.4, Defender, senza l'antivirus aziendale). Ripresi:

- **W1**: OK. Prima suite 1951 passati, 1 fallito, 24 ignorati: `a_submodule_named_with_a_space_is_listed_as_any_other`
  riceveva `v2\r\n` perché il clone di `Third Party/x` prendeva il `core.autocrlf=true` di sistema di Git for
  Windows (difetto del test, corretto). Suite finale dopo le correzioni: **1956 passati, 0 falliti, 24 ignorati**
  (83 binari); fmt e clippy `-D warnings` puliti.
- **W2**: ancora parziale. La scala di Windows non è stata cambiata (impostazione di sistema); con lo zoom
  dell'app a 110, 120, 140 e 150% l'anteprima Markdown resta leggibile e intera. Il layout a 800 px resta
  nella roadmap.

Non ripresi, esito invariato: W3, W5, W6, W13, W14, W16, W17, W20, W22, W23 (OK come sopra); W12 e W21
(parziali come sopra); W8 e W9 rimandano a W17 e W16. Ancora non provati, con il motivo sopra e la voce
nella sezione 2 della roadmap: W4 (serve Windows 10 con OpenSSH 8.1), W7 (trascinamento da Explorer), W10 e
W18 (aggiornamento dell'installer, non su quella vera di Matteo), W11 (nessun Azure DevOps Server), W15
(registra attività nell'Utilità di pianificazione), W19 (nessun Mac).

## 14. Baseline finale su Linux

Su Linux nativo (Rust 1.99.1 di Arch), 16/11/2026, al commit `54dc1db` (fine delle fasi 0–8 e dei
controlli su Windows), senza modificare il codice:

- `cargo test --workspace --locked --no-fail-fast`: 1547 passati, 0 falliti, 13 ignorati (58 binari
  di test). Su Windows: 1525 passati, 0 falliti, 14 ignorati.
- `cargo fmt --all --check`: pulito.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: nessun avviso.
- clippy per `aarch64-apple-darwin` e `x86_64-pc-windows-msvc` (`ctrlgit-core` e `ctrlgit-ui`):
  nessun avviso, con una toolchain rustup 1.99.1 isolata nello scratchpad.
- Non controllato: `cargo deny` (dipendenze invariate), la finestra vera, macOS a run time.
