# Code review completa (novembre 2026)

Risultati della review pianificata in `PIANO_CODE_REVIEW.md`, sul commit `11e4652` (v0.14.0 +
2 commit). Formato, gravità e stato di verifica sono quelli descritti nel piano.

## Riepilogo

| # | Gravità | Stato | Punto | Esito |
| :--- | :--- | :--- | :--- | :--- |
| 0.1 | Medio | Verificato sul codice | La CI non controlla lint, formattazione né dipendenze | **Corretto** |
| 0.2 | Medio | Verificato sul codice | I pacchetti non includono le licenze delle dipendenze | **Corretto** |
| 0.3 | Basso | Riprodotto | Clippy: 139 avvisi (uno nascondeva il bug 0.10) | **Corretto** |
| 0.4 | Basso | Riprodotto | rustfmt: 86 file su 105 non formattati | **Corretto** |
| 0.5 | Basso | Riprodotto | Due dipendenze a versioni ritirate (yanked) | **Corretto** |
| 0.6 | Basso | Riprodotto | Sei crate non più mantenuti, uno solo eliminabile da noi | **Corretto** (`instant`); gli altri accettati |
| 0.7 | Basso | Verificato sul codice | Tre dipendenze dichiarate e mai usate | **Corretto** |
| 0.8 | Basso | Riprodotto | Moduli con poca copertura: `forge.rs` (51%) in testa | Rimandato alle fasi 1–5 |
| 0.9 | Basso | Verificato sul codice | Skill `verify` superata: parla di ~380 test, sono 944 | **Corretto** |
| 0.10 | Medio | Riprodotto | Shift+click nella lista Staged piatta non seleziona l'intervallo | **Corretto** |
| 1.1 | Medio | Riprodotto | Un ref che inizia con `-` arriva a git come opzione: `--output=` sovrascrive un file | **Corretto** |
| 1.2 | Medio | Riprodotto | Aprire un repository esegue i comandi del suo `.git/config` (filtri, `core.fsmonitor`) e i suoi hook | **Corretto** |
| 1.3 | Medio | Verificato sul codice | `GH_ENTERPRISE_TOKEN` inviato a ogni host che contiene "github", all'apertura | **Corretto** |
| 1.4 | Medio | Riprodotto | Il token GitLab (`PRIVATE-TOKEN`) segue i redirect verso altri host | **Corretto** |
| 1.5 | Basso | Verificato sul codice | Gli URL delle PR dati dal server si aprono senza controllare lo schema | **Corretto** |
| 1.6 | Basso | Verificato sul codice | Le tre versioni di un conflitto vanno in `/tmp` leggibili da tutti | **Corretto** |
| 1.7 | Basso | Verificato sul codice | curl legge `~/.curlrc`; il proxy degli avatar va sulla riga di comando | **Corretto** |

---

## Fase 0 — Baseline automatica

Strumenti: rustc/cargo 1.99.1 (Arch), clippy, rustfmt, cargo-audit 0.22.2, cargo-deny,
cargo-machete, cargo-llvm-cov con llvm-cov di sistema. Gli strumenti sono stati installati fuori
dal progetto; nel repository non è cambiato nulla.

### Suite di test (riferimento)

`cargo test --workspace --locked --no-fail-fast` da pulito: **935 superati, 0 falliti, 9 ignorati**
in 29 binari. Compilazione ~10 min (6 core), esecuzione ~31 s; il binario più lento è
`ctrlgit_ui` (494 test, 14 s), poi `history_pages` (8 test, 4,8 s). Gli ignorati sono 6 benchmark
(`CTRLGIT_BENCH_REPO`), il confronto in-process/CLI su un repo esterno, il test di rete degli
avatar, quello del portachiavi di sistema e la compilazione di tutte le grammatiche: ognuno
dichiara il motivo. Nessun avviso del compilatore.

### 0.1 — La CI non controlla lint, formattazione né dipendenze · Medio

**Dove**: `.github/workflows/release.yml` (job `test`, riga 54); nessun altro workflow, nessun
`dependabot.yml`.

**Cosa succede**: la CI esegue solo `cargo test`. Clippy, `cargo fmt --check` e `cargo audit` non
girano mai, quindi gli avvisi crescono (0.3), la formattazione diverge (0.4) e una vulnerabilità
pubblicata in una dipendenza non viene segnalata da nessuno. Il workspace non ha
`[workspace.lints]` né `rust-version`.

**Correzione proposta**:
1. un job `lint` su Ubuntu: `cargo clippy --workspace --all-targets --locked -- -D warnings` e
   `cargo fmt --all --check`, da attivare dopo 0.3 e 0.4;
2. un job `audit` (anche schedulato, settimanale) con `cargo audit -D warnings` o
   `cargo deny check advisories bans licenses`, con un `deny.toml` che elenca le licenze ammesse
   e le eccezioni note (0.6);
3. `.github/dependabot.yml` per `cargo` e `github-actions`;
4. `rust-version` nel workspace (edition 2024 richiede almeno 1.85) e `[workspace.lints]` con le
   regole che si vogliono tenere.

**Test**: la CI stessa.

### 0.2 — I pacchetti non includono le licenze delle dipendenze · Medio

**Dove**: `packaging/linux/nfpm.yaml:35`, `packaging/windows/ctrlgit.iss:43,63`, `package_macos` in
`scripts/package.sh:49` e `scripts/package.ps1`.

**Cosa succede**: i binari contengono 639 crate con licenze MIT (559), Apache-2.0 (448),
BSD-2/3, ISC, Zlib, Unicode-3.0, BSL-1.0, MPL-2.0 (`option-ext`, `uluru`) e i font di
`epaint_default_fonts` (OFL-1.1, Ubuntu-font-1.0). Quasi tutte chiedono di riprodurre l'avviso di
copyright e il testo della licenza nelle distribuzioni binarie; i pacchetti installano solo la
`LICENSE` di CtrlGit. Nessuna licenza è incompatibile con MIT: le uniche copyleft (GPL-2.0 di
`self_cell`, LGPL di `r-efi`) sono in alternativa a MIT/Apache, MPL-2.0 è a livello di file.

**Correzione proposta**: generare `THIRD_PARTY_LICENSES` con `cargo about` (o
`cargo deny list` + script) in `scripts/package.sh` e nel workflow di release, installarlo accanto
a `LICENSE` in tutti e tre i pacchetti e renderlo raggiungibile da *Settings → About*.

**Test**: lo smoke test dei pacchetti in `release.yml` controlla che il file ci sia.

### 0.3 — Clippy: 139 avvisi, nessun bug · Basso

**Riproduzione**: `cargo clippy --workspace --all-targets --locked` (5 min 46 s da pulito).

| Avvisi | Lint |
| ---: | :--- |
| 88 | `collapsible_if` |
| 5 | `needless_borrows_for_generic_args` |
| 4 | `needless_range_loop`, `too_many_arguments` |
| 3 | `type_complexity`, `cloned_ref_to_slice_refs`, `unnecessary_to_owned` |
| 2 | `field_reassign_with_default`, `manual_map`, `unnecessary_unwrap`, `op_ref`, `needless_borrow`, `items_after_test_module` |
| 1 | altri 15 lint |

File con più avvisi: `ctrlgit-ui/src/app.rs` (29), `graph/canvas.rs` (13), `inspector/mod.rs` (12),
`sidebar/mod.rs` (12), `ctrlgit-core/src/ops.rs` (10).

I due avvisi che potevano nascondere un errore sono innocui:
`if_same_then_else` in `ctrlgit-ui/src/settings.rs:479` (selezionato e hover usano lo stesso
colore di proposito) e `large_enum_variant` in `ctrlgit-core/src/repo.rs:36` (`RefreshOutcome`:
la variante grande è già in `Box`, quella segnalata è `Working`; costo trascurabile).

**Correzione proposta**: un commit solo con `cargo clippy --fix` (meccanico per
`collapsible_if`) più le correzioni a mano degli altri ~50, poi `-D warnings` in CI (0.1).
`too_many_arguments` e `type_complexity` si possono permettere in `[workspace.lints]` se non si
vuole rifattorizzare.

### 0.4 — rustfmt: 86 file su 105 non formattati · Basso

**Riproduzione**: `rustfmt --edition 2024 --check $(git ls-files '*.rs')`: 7.278 blocchi di
differenze in 86 file; sono formattati solo 15 file (fra cui `secrets.rs`, `credential_cache.rs`,
`watcher.rs`, `prefetch.rs`). In testa: `app/e2e_tests.rs` (1.560 blocchi), `conflict_merge.rs`
(711), `app.rs` (594), `diff_view.rs` (501), `ops.rs` (352), `ai.rs` (330).

La skill `verify` lo sa e chiede di non formattare il workspace per non sporcare i diff: è la
scelta giusta finché non si decide di formattare tutto una volta.

**Correzione proposta** (decisione del maintainer): un commit unico `cargo fmt --all` senza altre
modifiche, il suo hash in `.git-blame-ignore-revs`, `cargo fmt --all --check` in CI e la skill
`verify` aggiornata. Conviene farlo fra due rilasci e senza branch aperti, perché ogni branch in
corso andrà in conflitto quasi ovunque.

### 0.5 — Due dipendenze a versioni ritirate (yanked) · Basso

**Riproduzione**: `cargo audit`.

| Crate | Versione | Portata da | Versione corretta |
| :--- | :--- | :--- | :--- |
| `async-executor` | 1.14.0 | `accesskit_unix` ← `eframe` (solo Linux) | 1.14.1 |
| `clipboard-win` | 5.4.1 | `arboard` ← `egui-winit` (solo Windows) | 5.4.3 |

**Correzione proposta**: `cargo update -p async-executor -p clipboard-win` (compatibili in
semver, verificato con `--dry-run`), commit del solo `Cargo.lock`.

### 0.6 — Sei crate non più mantenuti · Basso

**Riproduzione**: `cargo audit` (nessuna vulnerabilità, 6 avvisi *unmaintained*).

| Avviso | Crate | Portato da | Cosa possiamo fare |
| :--- | :--- | :--- | :--- |
| RUSTSEC-2024-0384 | `instant` 0.1.13 | `notify-types` 1 ← `notify` 7 | passare a `notify` 8, che non lo usa più (**Dedotto**: da verificare con l'aggiornamento) |
| RUSTSEC-2025-0141 | `bincode` 1.3.3 | `syntect` 5.3 (anche via `two-face`) | niente, dipende da `syntect` |
| RUSTSEC-2026-0192 | `ttf-parser` 0.25.1 | `sctk-adwaita` ← `winit` | niente, dipende da `eframe` |
| RUSTSEC-2026-0370/0371/0372 | `zvariant`, `zvariant_derive`, `zbus_names` | `accesskit_unix` e `keyring` (secret-service) | niente per ora |

**Correzione proposta**: aggiornare `notify` a 8 (cambi d'API piccoli in `watcher.rs`); per gli
altri, elencarli come eccezioni motivate nel `deny.toml` di 0.1 e ricontrollarli a ogni
aggiornamento di `eframe`/`syntect`.

### 0.7 — Tre dipendenze dichiarate e mai usate · Basso

**Dove**: `apps/ctrlgit/Cargo.toml` (`log`), `crates/ctrlgit-ui/Cargo.toml:14-15` (`serde`,
`serde_json`).

**Riproduzione**: `cargo machete`; confermato con `grep`: nessun `log::` in
`apps/ctrlgit/src/main.rs`, nessun `serde`/`serde_json`/`Serialize`/`Deserialize` in
`crates/ctrlgit-ui/src`.

**Correzione proposta**: toglierle, `cargo build` per aggiornare `Cargo.lock`.

### 0.8 — Moduli con poca copertura · Basso

**Riproduzione**: `cargo llvm-cov --workspace --locked --no-fail-fast` (la build va su disco:
in `/tmp`, tmpfs da 16 GB, il linker muore con *bus error* per mancanza di spazio).

Totale **83,4% delle righe** (57.044 su 68.359), 83,7% delle funzioni. `ctrlgit-core` 87,9%,
`ctrlgit-ui` 81,6% (il conteggio include i moduli `#[cfg(test)]` dentro i file sorgente).

| Copertura | Righe scoperte | File | Nota |
| ---: | ---: | :--- | :--- |
| 22,8% | 203 | `ctrlgit-ui/src/dialog.rs` | dialoghi nativi dei file: i test non li aprono di proposito, atteso |
| **50,9%** | **661** | `ctrlgit-core/src/forge.rs` | PR/MR, `gh`/`glab`, chiamate `curl` con i token: da guardare nella fase 1 |
| 64,6% | 160 | `ctrlgit-ui/src/app/reflog_view.rs` | |
| 66,5% | 600 | `ctrlgit-ui/src/inspector/mod.rs` | |
| 68,3% | 950 | `ctrlgit-ui/src/sidebar/mod.rs` | |
| 69,9% | 3.825 | `ctrlgit-ui/src/app.rs` | in assoluto il più scoperto |
| 70,9% | 103 | `ctrlgit-core/src/avatars.rs` | rete, test reale ignorato |
| 74,1% | 211 | `ctrlgit-ui/src/terminal.rs` | |
| 75,4% | 704 | `ctrlgit-ui/src/graph/canvas.rs` | |
| 87,7% | 640 | `ctrlgit-core/src/ops.rs` | buona in percentuale, ma sono le operazioni git |

**Correzione proposta**: nessuna soglia in CI per ora. Le fasi 1–5 useranno questa tabella per
decidere dove servono test: per primi `forge.rs` (parsing delle risposte, errori, token) e i rami
di `ops.rs` rimasti scoperti. Un report HTML per riga si ottiene con `cargo llvm-cov --html`.

### 0.9 — Skill `verify` superata · Basso

**Dove**: `.claude/skills/verify/SKILL.md`, sezione 2: "All ~380 tests should pass".

**Cosa succede**: i test sono 944 (935 eseguiti + 9 ignorati). Il resto della skill è corretto
(comandi, avvertenza su fmt e clippy, durata dei test dopo la build).

**Correzione proposta**: aggiornare il numero (o togliere il numero e scrivere "tutti").

### 0.10 — Shift+click nella lista Staged piatta non seleziona l'intervallo · Medio

Trovato correggendo gli avvisi `unnecessary_unwrap` e `needless_range_loop` di 0.3.

**Dove**: `crates/ctrlgit-ui/src/inspector/mod.rs`, gestione del clic nella lista Staged in modalità
piatta (`files_tree_view` spento).

**Cosa succede**: con Shift+click l'intervallo veniva aggiunto a `selected_files`, la selezione
della lista **Unstaged**, e subito dopo `SelectWorkingFile { is_staged: true }` la svuotava. Nella
lista Staged restava selezionato solo il primo file: l'intervallo non si poteva scegliere, quindi
nemmeno togliere dallo stage più file insieme. In modalità albero (il default) e nella lista
Unstaged funzionava.

**Riproduzione**: test e2e
`e2e_shift_click_selects_a_run_in_the_flat_staged_and_unstaged_lists`, che prima della correzione
falliva con `left: ["s1.txt"]`, `right: ["s1.txt", "s2.txt", "s3.txt"]`.

**Correzione**: l'intervallo va in `selected_staged_files`; tolti gli `unwrap` (`if let (true,
Some(anchor))`) e i cicli per indice, nelle due liste e in `file_tree.rs`.

### Correzioni applicate (fase 0)

| Punto | Cosa è cambiato |
| :--- | :--- |
| 0.1 | Job `lint` in `release.yml` (`cargo fmt --all --check`, clippy `-D warnings`; `prepare` lo aspetta). Nuovo workflow `deny.yml` con `cargo deny check` su ogni modifica alle dipendenze e ogni lunedì, configurato da `deny.toml` (licenze ammesse, *yanked* e vulnerabilità = errore, *unmaintained* solo se diretti). `dependabot.yml` per cargo (settimanale, minor/patch raggruppati) e GitHub Actions (mensile). `rust-version = "1.95"` (il minimo di egui 0.37), `[workspace.lints]`, `publish = false` sui tre crate. |
| 0.2 | `scripts/third_party_licenses.sh` (cargo-about, `packaging/about.toml` + `about.hbs`) scrive `THIRD_PARTY_LICENSES.txt`: 546 crate, testi completi, i crate di CtrlGit esclusi. Installato accanto a `LICENSE` in deb/rpm/pacman (`/usr/share/licenses/ctrlgit/`), AppImage, `CtrlGit.app/Contents/Resources`, installer e zip Windows. cargo-about installato in CI con `taiki-e/install-action` (versione fissa); gli smoke test controllano il file in ogni pacchetto. Non esiste una pagina *About* nelle Settings: il file resta solo nei pacchetti. |
| 0.3 | `cargo clippy --fix` per 112 avvisi, gli altri a mano. `too_many_arguments` e `type_complexity` permessi in `[workspace.lints]`; due `#[allow]` motivati (`needless_range_loop` in `text_diff.rs`, `large_enum_variant` su `RefreshOutcome`). `cargo clippy --workspace --all-targets -- -D warnings` passa. |
| 0.4 | `cargo fmt --all` in un commit a sé, elencato in `.git-blame-ignore-revs`. |
| 0.5 | `async-executor` 1.14.1, `clipboard-win` 5.4.3. |
| 0.6 | `notify` 8.2 (nessuna modifica al codice): `instant` non è più nell'albero. Gli altri cinque sono transitivi e `deny.toml` li accetta (`unmaintained = "workspace"`). |
| 0.7 | Tolti `log` da `apps/ctrlgit`, `serde` e `serde_json` da `ctrlgit-ui`. |
| 0.9 | Skill `verify` riscritta per le nuove regole (fmt e clippy su tutto il workspace, come la CI); aggiornati anche la skill `release`, `DEVELOPMENT.md`, il README e i task di VS Code (*Format*, *Check formatting*). |

### Piste per le fasi successive

- `forge.rs:670` e `avatars.rs:239` chiamano `curl` come processo esterno: controllare nella fase
  1 se token e header passano dalla riga di comando (visibili in `ps` ad altri utenti) o da
  stdin/file.
- `unsafe` in `askpass.rs` e `git/exec.rs` (fase 1).
- `ctrlgit-core` non ha un client HTTP proprio: tutte le richieste di rete passano da `curl`,
  `gh`, `glab` o dalla CLI dell'agente AI (`ai.rs:1682`).

---

## Fase 1 — Sicurezza

Letti: `forge.rs` (richieste REST, token), `avatars.rs`, le richieste HTTP di `ai.rs`,
`askpass.rs`, `credential_cache.rs`, `secrets.rs`, i blocchi `unsafe`, le chiamate a git con nomi
di ref, `mergetool.rs`, l'apertura di URL e file, i file temporanei. Le riproduzioni sono state
fatte con test temporanei contro `ctrlgit-core` (poi tolti), git 2.56 e curl 8.23.

### Cosa è a posto

- **Token e chiavi non passano mai dalla riga di comando**: forge e AI scrivono URL, header e
  corpo sullo standard input di curl (`--config -`), con le virgolette di curl corrette
  (`curl_config_quote`). La pista della fase 0 è chiusa.
- **Segreti salvati**: token e chiavi AI sono nel portachiavi di sistema (`secrets.rs`), mai in
  `config.json` (`skip_serializing`), quindi nemmeno nell'esportazione delle impostazioni. Un token
  salvato per un server viene dato solo a quel server.
- **Askpass e credential helper**: socket Unix in una cartella `0700` creata nuova (su Windows
  TCP su loopback), due token casuali da 32 byte (uno per chiedere, uno solo per leggere/scrivere
  credenziali) confrontati a tempo costante (`same_secret`), messaggi limitati a 64 KB, nessun
  log delle risposte, password sovrascritte in memoria. I comandi in background non possono
  chiedere nulla.
- **`unsafe`**: due blocchi, entrambi corretti (`setsid` in `pre_exec`, async-signal-safe;
  `kill(-pgid)` su un gruppo creato con `process_group(0)` e non ancora raccolto).
- **AI**: le richieste HTTP non seguono redirect; la cartella di lavoro delle CLI è creata `0700`
  con `create` (rifiuta una cartella già esistente).
- **Push e pull** rifiutano remote e branch che iniziano con `-` (`ops.rs:175-258`), come
  `show` con una revisione (`ops.rs:4956`, `5203`) e `add_remote`/`rename_remote`.

### 1.1 — Un ref che inizia con `-` arriva a git come opzione · Medio

**Dove**: le funzioni di `ops.rs` che passano a git un nome di ref o una revisione così come
arrivano: `get_compare_files` / `compare_files` (`ops.rs:3944-3997`), `checkout` (481),
`merge` (982), `fast_forward_branch` (561), `delete_branch` (686), `rename_branch` (692),
`reset` (996), `cherry_pick` (1002), `format-patch` (6984), e in generale le circa 80 chiamate
a `diff`/`log`/`show`/`blame` del core. `resolve_commit` (`ops.rs:3914`) ripiega su
`git rev-parse --verify <rev>^{commit}`, dove il nome è di nuovo un'opzione.

**Cosa succede**: git accetta ref che iniziano con `-` (`refs/heads/-evil`,
`refs/tags/--upload-pack=x`) e un remote li consegna con un normale clone o fetch. Dove il nome
finisce in posizione di argomento, git lo legge come opzione. Con `diff` e `log`,
`--output=<file>` scrive l'output in un file scelto da chi ha creato il tag, anche con un path
relativo alla cartella del repository (`--output=../../.bashrc`, `--output=.git/config`).
`checkout` e `merge` rifiutano l'opzione sconosciuta, quindi lì il danno si limita a un errore.

**Cosa ci si aspetta**: nessun nome di ref, path o URL che arriva da un repository deve poter
diventare un'opzione (lo fanno git stesso con `--end-of-options` dalla 2.24, e le GUI con la
risoluzione del nome prima del comando).

**Riproduzione** (test temporaneo): un upstream con il tag `--output=<tmp>/pwned.txt`, clonato.
- `ops::get_compare_files(root, "HEAD~1", tag)` esegue
  `git diff --name-status -z HEAD~1 --output=<tmp>/pwned.txt` e **scrive il file**; lo stesso con
  `WORKING_TREE`.
- Il flusso della scheda Compare (`compare_view.rs:692-700`) risolve prima i nomi con
  `resolve_commit`: con le letture in-process accese (default) gix risolve il tag nel suo SHA e
  il file non viene scritto; **con le letture in-process spente** `rev-parse` fallisce, il nome
  passa intatto e il file viene scritto.
- `ops::checkout` e `ops::merge` con lo stesso tag: `error: unknown option 'output=…'`.

**Correzione proposta**: un unico punto di controllo invece di 80.
1. Le revisioni passate a git dal core passano da un helper (`rev_arg`) che rifiuta un valore che
   inizia con `-` con un errore chiaro ("A reference named '…' looks like an option"), il
   controllo che `push`, `pull` e `show` già fanno a mano.
2. Dove git lo permette, `--end-of-options` prima delle revisioni (`diff`, `log`, `rev-parse
   --verify`, `merge`, `checkout`...; git ≥ 2.24, il README chiede 2.30).
3. Nella UI, i ref con nomi che iniziano con `-` restano visibili ma con un avviso.

**Test**: per ogni funzione pubblica di `ops` che prende una revisione, un tag `--output=<file>`
non scrive il file e la funzione restituisce l'errore; la scheda Compare con le letture
in-process spente non scrive il file.

### 1.2 — Aprire un repository esegue i comandi del suo `.git/config` · Medio

**Dove**: l'apertura di un repository (`repo::assemble_repo_state` e le letture che seguono),
in-process e con git.

**Cosa succede**: un repository scaricato come archivio, o copiato da un altro utente, porta con
sé `.git/config`. Quando CtrlGit lo apre e legge lo stato del working tree:
- i filtri di `.gitattributes` (`filter.<nome>.clean`) vengono eseguiti, **anche con le letture
  in-process** (gix esegue i driver dei filtri come git);
- `core.fsmonitor = <comando>` viene eseguito con le letture in-process spente (gix non lo usa).

È esattamente quello che fa `git status` in quella cartella: la documentazione di git dice di non
eseguire git in un repository non fidato, e `safe.directory` protegge solo dai repository di
altri utenti. La differenza è che CtrlGit lo fa da solo, all'apertura e a ogni refresh, senza
che l'utente esegua un comando. VS Code risolve con la *Workspace Trust* (in modalità ristretta
l'estensione Git è spenta); GitHub Desktop, Fork e GitKraken si comportano come git.

**Riproduzione** (test temporaneo): un repository con `.gitattributes` `*.txt filter=evil`,
`filter.evil.clean = touch <marker>; cat`, `core.fsmonitor = touch <marker2>; false #` e un file
modificato. `assemble_repo_state`: in-process acceso → filtro eseguito, fsmonitor no;
in-process spento → entrambi eseguiti.

**Correzione proposta** (decisione del maintainer, cambia l'esperienza d'uso):
- *minima*: documentarlo nella guida (sezione sicurezza), come fa git;
- *consigliata*: all'apertura di un repository di cui CtrlGit non ha ancora la fiducia, leggere
  la configurazione locale (`.git/config` e gli `include`) e, se contiene chiavi che eseguono
  comandi (`core.fsmonitor` con un path, `core.sshCommand`, `core.pager`, `core.editor`,
  `core.hooksPath`, `diff.external`, `diff.*.textconv`, `filter.*.clean|smudge|process`,
  `merge.*.driver`, `credential.helper` con `!`, `gpg.program`, `uploadpack.packObjectsHook`...),
  chiedere una volta se fidarsi, mostrando le chiavi; finché non c'è risposta, leggere senza
  eseguirle (`-c filter.<nome>.process= ...` vuoti, `core.fsmonitor=false`) o non leggere il
  working tree. Le cartelle create o clonate da CtrlGit sono fidate da subito.

**Test**: con un repository come quello della riproduzione, l'apertura non crea i marker finché
l'utente non concede la fiducia; dopo sì.

**Aggiunta durante la correzione**: anche gli **hook** contano. `git status` scrive l'indice quando
può (aggiornamento opportunistico) e così esegue `.git/hooks/post-index-change`: verificato con git
2.56 (con `GIT_OPTIONAL_LOCKS=0` non lo esegue). Un archivio con un hook del genere esegue codice
all'apertura come un filtro.

### 1.3 — `GH_ENTERPRISE_TOKEN` inviato a ogni host che contiene "github" · Medio

**Dove**: `forge.rs:226` (`parse_forge_url`: un host che contiene `github` è GitHub),
`forge.rs:386` (`get_saved_forge_token`: per un host GitHub diverso da `github.com` usa
`GH_ENTERPRISE_TOKEN` / `GITHUB_ENTERPRISE_TOKEN`), `app.rs:6563` e `5698` (le PR si caricano da
sole all'apertura e a ogni refresh).

**Cosa succede**: un repository il cui `origin` è `https://github.example-attacker.com/a/b` (un
archivio scaricato, o un clone da un mirror) fa partire all'apertura una richiesta REST a
`https://github.example-attacker.com/api/v3/repos/a/b/pulls` con
`Authorization: Bearer $GH_ENTERPRISE_TOKEN`, se l'utente ha quella variabile. Il token del
GitHub Enterprise aziendale arriva a un server qualsiasi senza nessuna azione dell'utente.
`gh` usa la variabile per ogni host enterprise allo stesso modo, ma solo quando l'utente lancia
un comando; i token GitLab e Azure da variabile, invece, vanno solo all'host configurato.

**Correzione proposta**: come per GitLab, la variabile vale solo per l'host enterprise
configurato in Settings o in `GH_HOST`; per gli altri host, solo il token salvato per quell'host
esatto o nessuno (le PR pubbliche si leggono comunque).

**Test**: unit test su `get_saved_forge_token` con `GH_ENTERPRISE_TOKEN` impostata: nessun token
per `github.example.com` non configurato, il token per l'host configurato.

### 1.4 — Il token GitLab segue i redirect verso altri host · Medio

**Dove**: `forge.rs:792` (`run_forge_curl` segue i redirect), con l'header `PRIVATE-TOKEN`
(`forge.rs:875`, `963`).

**Cosa succede**: curl toglie `Authorization` e `Cookie` quando un redirect porta a un altro host,
ma inoltra gli header personalizzati. Un server GitLab (o un suo proxy) che risponde con un
redirect manda il token a qualunque host indichi; i redirect possono anche passare da `https` a
`http`.

**Riproduzione** (test temporaneo): un server su `127.0.0.1:18761` che risponde `302` verso
`localhost:18762`; `run_forge_curl` con `PRIVATE-TOKEN: glpat-SECRET` e `Authorization: Bearer
SECRET2`. Il secondo server riceve `PRIVATE-TOKEN: glpat-SECRET`, non `Authorization`.

**Correzione proposta**: per GitLab, `Authorization: Bearer <token>` (GitLab lo accetta anche per
i Personal Access Token), così curl lo toglie sui redirect verso altri host; nel config di curl
`proto-redir = "=https"` quando l'URL di partenza è `https`. In alternativa, non seguire i
redirect quando c'è un token e seguirli a mano solo verso lo stesso host.

**Test**: con due server locali come nella riproduzione, il secondo non riceve il token.

### 1.5 — Gli URL delle PR dati dal server si aprono senza controllare lo schema · Basso

**Dove**: `app.rs:7127` (`ViewPullRequestWeb`), `app.rs:14344` (bottone *Web*): `open::that_detached`
su `html_url` / `web_url` della risposta del server (`forge.rs:1536`, `1589`).

**Cosa succede**: un server forge malevolo (anche quello raggiunto da sé per 1.3) può restituire
come URL di una PR `file:///…`, `smb://…` o un protocollo registrato del sistema
(`ms-msdt:` su Windows): al clic su *Web* il sistema apre quello che l'URL indica.

**Correzione proposta**: aprire solo URL `https://` (e `http://` solo se l'host è quello del
forge configurato); gli altri restano copiabili ma non si aprono, con un messaggio.

### 1.6 — Le versioni di un conflitto vanno in `/tmp` leggibili da tutti · Basso

**Dove**: `mergetool.rs:241` (`prepare_merge_files`).

**Cosa succede**: la cartella `ctrlgit-merge-<pid>-<nanosecondi>` è creata con `create_dir_all`
(accetta una cartella già esistente) e i permessi di default, e i file base/ours/theirs con
`fs::write` (`0644` con l'umask comune). Su Linux `/tmp` è condivisa fra gli utenti: altri utenti
della macchina possono leggere il contenuto dei file in conflitto. Su macOS e Windows la cartella
temporanea è dell'utente.

**Correzione proposta**: come `ai.rs:2015`: nome con byte casuali, `DirBuilder` con `mode(0o700)`
e `create` (non `create_dir_all`).

### 1.7 — curl legge `~/.curlrc`; il proxy degli avatar va sulla riga di comando · Basso

**Dove**: `forge.rs:761` e `avatars.rs:239`.

**Cosa succede**:
- curl legge `~/.curlrc` se `-q` non è il primo argomento: un `insecure` lì toglie il controllo
  del certificato che il commento di `curl_request` promette ("The server's certificate is always
  checked").
- `curl_fetch` passa `http.proxy` di git con `--proxy <url>`: un proxy con credenziali
  (`http://utente:password@proxy`) è visibile in `ps` agli altri utenti.

**Correzione proposta**: `-q` come primo argomento in tutte e due le chiamate; il proxy degli
avatar nel config su stdin come per forge.

### Note

- **Avatar**: con `ctrlgit.avatars.download` (attivo di default, come GitKraken) l'hash SHA-256
  dell'email di ogni autore va a Gravatar. È documentato in Settings; nessuna correzione.
- **Credential helper e processi figli**: un hook o un filtro eseguito da un git avviato da
  CtrlGit eredita il token del credential helper e può leggere le credenziali salvate, come con
  `git credential fill` e gli helper di sistema. Stessa esposizione di git; 1.2 la riduce.

### Correzioni applicate (fase 1)

| Punto | Cosa è cambiato | Test |
| :--- | :--- | :--- |
| 1.1 | `ops::not_an_option` rifiuta un valore che inizia con `-` ("'…' is not a valid reference: git would read it as an option.") in 49 funzioni pubbliche di `ops` che passano a git revisioni, ref, branch, tag, stash o remote (compare, checkout, merge, rebase, reset, cherry-pick, revert, branch e tag, file history, blame, patch...); `checked_commit` lo usa. `clone` mette `--` prima dell'URL. | `tests/option_like_names.rs`: un tag `--output=<file>` clonato non scrive il file in nessuna delle funzioni ed è rifiutato; un branch `-f` non fa un checkout forzato e non viene cancellato; un URL `--upload-pack=…` non esegue niente |
| 1.2 | Nuovo modulo `trust.rs`: `commands_run_by` elenca, senza eseguire nulla (`git config --list --show-scope --includes -z` e la cartella degli hook), le chiavi locali che eseguono comandi (`core.fsmonitor` non booleano, `core.sshCommand`, `core.pager`, `core.editor`, `core.hooksPath`, `diff.external`, `diff.*.textconv`, `filter.*.clean/smudge/process`, `merge.*.driver`, `mergetool/difftool.*.cmd`, `gpg.program`, `credential.helper` con `!` o un path, `submodule.*.update` con `!`, `protocol.ext.allow=always`, `remote.*.uploadpack`...) e gli hook eseguibili; esclusi i filtri e gli hook di Git LFS come li scrive `git lfs install`, gli hook identici a quelli di `init.templateDir`, la configurazione globale e di sistema. `open_repository_now` e l'avvio chiedono **Trust This Repository?** prima di leggere qualunque cosa; **Trust and Open** salva la chiave (la cartella `.git` comune, quindi vale per tutti i worktree) in `ctrlgit.security.trustedRepositories`; **Don't Open** lascia aperto il repository corrente. Un repository senza comandi apre subito (controllato una volta per sessione). *Settings → Git & Identity → Trusted Repositories* elenca e dimentica. | unit test in `trust.rs`; `tests/repo_trust.rs` (repository normale con LFS = niente; fsmonitor, filtro da un file incluso, hook = elencati; i worktree condividono la fiducia); e2e `e2e_a_repository_that_runs_commands_opens_only_once_trusted` (il filtro non gira prima della fiducia, Don't Open, Trust and Open, Settings → Forget) e `e2e_at_startup_a_repository_that_runs_commands_waits_to_be_trusted`; i due e2e che aggiungono hook aprono il repository già fidato (`Driver::open_trusted`) |
| 1.3 | `GH_ENTERPRISE_TOKEN` solo per l'host GitHub configurato in Settings o in `GH_HOST`, come già per GitLab. | `tests/forge_env_tokens.rs` |
| 1.4 | `gitlab_request`: `Authorization: Bearer`, poi solo su un 401 `PRIVATE-TOKEN` senza seguire redirect; `proto-redir = "=https"` quando la richiesta parte da `https`. | `tests/forge_redirects.rs` (due server locali: il secondo non riceve il token), `a_redirect_from_https_stays_on_https` |
| 1.5 | `forge::is_web_url`: si aprono solo `https://` e `http://`; altrimenti un messaggio, e il bottone *Web* non compare. | `only_web_addresses_from_a_server_are_opened` |
| 1.6 | `mergetool::private_temp_dir`: nome con byte casuali, `0700`, `create` (rifiuta una cartella esistente). | `the_versions_in_conflict_go_to_a_new_folder_only_the_user_opens` |
| 1.7 | `-q` come primo argomento di curl in forge e avatar; il proxy degli avatar in `https_proxy`/`HTTPS_PROXY` nell'ambiente del processo. | — (verificato sul codice) |
