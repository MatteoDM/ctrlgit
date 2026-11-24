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
| 0.8 | Basso | Riprodotto | Moduli con poca copertura: `forge.rs` (51%) in testa | **Corretto per `forge.rs`** (60% → 91% delle righe di `ctrlgit-core`, vedi *Ripresa*), `app/prompt_modal.rs` (57% → 79%) e `app/actions.rs` (32% → 41%, vedi *Quarta ripresa*); gli altri moduli rimisurati nella *Terza ripresa*, rimandati |
| 0.9 | Basso | Verificato sul codice | Skill `verify` superata: parla di ~380 test, sono 944 | **Corretto** |
| 0.10 | Medio | Riprodotto | Shift+click nella lista Staged piatta non seleziona l'intervallo | **Corretto** |
| 1.1 | Medio | Riprodotto | Un ref che inizia con `-` arriva a git come opzione: `--output=` sovrascrive un file | **Corretto** |
| 1.2 | Medio | Riprodotto | Aprire un repository esegue i comandi del suo `.git/config` (filtri, `core.fsmonitor`) e i suoi hook | **Corretto** |
| 1.3 | Medio | Verificato sul codice | `GH_ENTERPRISE_TOKEN` inviato a ogni host che contiene "github", all'apertura | **Corretto** |
| 1.4 | Medio | Riprodotto | Il token GitLab (`PRIVATE-TOKEN`) segue i redirect verso altri host | **Corretto** |
| 1.5 | Basso | Verificato sul codice | Gli URL delle PR dati dal server si aprono senza controllare lo schema | **Corretto** |
| 1.6 | Basso | Verificato sul codice | Le tre versioni di un conflitto vanno in `/tmp` leggibili da tutti | **Corretto** |
| 1.7 | Basso | Verificato sul codice | curl legge `~/.curlrc`; il proxy degli avatar va sulla riga di comando | **Corretto** |
| 2.1 | Alto | Riprodotto | Un comando git con molto stdin si blocca: il reword di un commit con ~2.000 discendenti blocca la coda locale per sempre | **Corretto** |
| 2.2 | Medio | Riprodotto | Lavori locali e azioni git girano insieme; un `index.lock` vivo viene proposto come da rimuovere | **Corretto** |
| 2.3 | Medio | Riprodotto | Modalità modifica di Compare: un file non modificabile viene riletto per intero a ogni frame | **Corretto** |
| 2.4 | Medio | Verificato sul codice | Un panic in un thread in background lascia l'app ferma su "in corso" | **Corretto** |
| 2.5 | Medio | Verificato sul codice | Il pool dei repository gix non ha un proprietario: i repository chiusi tengono handle e cache | **Corretto** |
| 2.6 | Medio | Verificato sul codice | Fetch, push, pull e LFS non si annullano; un'azione blocca tutte le tab | **Corretto** |
| 2.7 | Medio | Verificato sul codice | Un thread per ogni diff e dettaglio richiesto: con i tasti freccia si accumulano | **Corretto** |
| 2.8 | Basso | Verificato sul codice | Comandi git e accessi al disco sul thread UI nei gestori dei clic | **Corretto** (le letture al clic in un secondo passo, vedi *Ripresa*) |
| 2.9 | Basso | Verificato sul codice | Il dialogo Clone controlla la cartella di destinazione a ogni frame | **Corretto** |
| 2.10 | Basso | Verificato sul codice | Un refresh partito prima di un lavoro locale viene mostrato dopo | **Corretto** |
| 2.11 | Basso | Verificato sul codice | Lock avvelenati: alcune funzioni si spengono in silenzio per la sessione | **Corretto** (i lock del core e di Compare) |
| 2.12 | Basso | Verificato sul codice | Il watcher si sveglia ogni 100 ms per sempre | **Corretto** |
| 3.1 | Alto | Riprodotto | Il cursore nel diff resta dopo che il refresh rilegge il file: l'app va in panic | **Corretto** |
| 3.2 | Alto | Riprodotto | *Go to file* va in panic con cartelle dal nome non latino (`日本語/a.rs`) | **Corretto** |
| 3.3 | Medio | Riprodotto | `config.json` illeggibile: impostazioni azzerate senza avviso; se non è UTF-8, senza backup | **Corretto** |
| 3.4 | Medio | Riprodotto (core) | Nessun limite alla dimensione di un diff: un file di testo da 300 MB costa più di 600 MB | **Corretto** |
| 3.5 | Basso | Riprodotto | Un nome di file non UTF-8 si vede come `caf�.txt` e le azioni sul file falliscono | **Corretto in parte** (messaggio chiaro) |
| 3.6 | Basso | Riprodotto | `parse_status` e `parse_diff_stat` tagliano per byte: panic con output malformato | **Corretto** |
| 3.7 | Basso | Riprodotto | `config.json` di una versione futura: al salvataggio torna alla versione 3 | **Corretto** |
| 3.8 | Basso | Verificato sul codice | `fit::chip` va in panic se un giorno la riga è stretta | **Corretto** |
| 4.1 | Alto | Riprodotto | *Force with lease* di un branch senza upstream cancella dal remoto i commit di un altro | **Corretto** |
| 4.2 | Medio | Riprodotto | Il reword dell'ultimo commit ci mette dentro anche quello che è in stage | **Corretto** |
| 4.3 | Medio | Riprodotto | Undo dopo Stash, Unstage All o Discard All dice "Undid the reset" e non fa niente | **Corretto** |
| 4.4 | Medio | Riprodotto | Il revert di più commit con la stessa data li applica in un ordine a caso | **Corretto** |
| 4.5 | Medio | Riprodotto | Lo stash dei file selezionati legge i nomi come pattern | **Corretto** |
| 4.6 | Medio | Riprodotto | *Ignore file* su `pages/[id].tsx` nasconde altri file, non il file scelto | **Corretto** |
| 4.7 | Medio | Riprodotto | Con `status.showUntrackedFiles=no` lo stato in process e quello di git sono diversi | **Corretto** |
| 4.8 | Basso | Riprodotto | Un rename nella cartella di lavoro (` R`) produce righe senza senso nella lista | **Corretto** |
| 4.9 | Basso | Verificato sul codice | Il merge tool esterno riceve le versioni senza i filtri di git | **Corretto** |
| 4.10 | Basso | Riprodotto | La copia dei file in un worktree nuovo segue i link simbolici | **Corretto** |
| 4.11 | Basso | Verificato sul codice | L'autosquash sceglie il primo commit che inizia con il soggetto | **Corretto** (`amend!` resta fuori) |
| 4.12 | Basso | Verificato sul codice | "Skip hooks when replaying commits" non vale per un continue con il messaggio | **Corretto** |
| 5.1 | Alto | Riprodotto | *Start Rebase* con un piano preparato prima di un commit nuovo toglie quel commit dal branch | **Corretto** |
| 5.2 | Medio | Riprodotto | Ctrl+Enter in un dialogo (per esempio *Create Tag*) fa anche il commit del messaggio a metà | **Corretto** |
| 5.3 | Medio | Verificato sul codice | *Force Remove Worktree* cancella le modifiche non committate del worktree senza chiedere | **Corretto** |
| 5.4 | Medio | Riprodotto | *Restart Conflicts* butta le risoluzioni fatte a mano senza chiedere | **Corretto** |
| 5.5 | Medio | Verificato sul codice | *Reset Defaults* azzera senza chiedere anche repository, categorie e repository fidati | **Corretto** |
| 5.6 | Medio | Riprodotto | Dopo un refresh lo Shift+clic nel grafo parte dalla riga sbagliata | **Corretto** |
| 5.7 | Basso | Riprodotto | Alt+← mentre si scrive chiude il file aperto o porta al repository padre | **Corretto** |
| 5.8 | Basso | Verificato sul codice | Alcuni errori si vedono come notizie: 5 secondi, in blu, senza link alla Git Console | **Corretto in parte** (vedi sotto e *Terza ripresa*) |
| 6.1 | Medio | Riprodotto | Diff di 100.000 righe: 11,6 ms per frame invece di 2,3 (il controllo "binario o LFS" rilegge tutto il diff) | **Corretto** |
| 6.2 | Medio | Riprodotto | La barra laterale disegna tutti i ref a ogni frame: 17,6 ms con 9.399 ref | **Corretto in parte**, il resto accettato con i numeri di Windows (vedi *Quinta ripresa*) |
| 6.3 | Medio | Riprodotto | Le liste dei file cambiati passano su tutte le righe: 13,3 ms con 50.001 file | **Corretto** |
| 6.4 | Basso | Riprodotto | Scheda Files con le cartelle aperte: 12,4 ms per frame con 80.001 file | **Corretto** |
| 6.5 | Basso | Riprodotto | Palette dei file: `git ls-files` sul thread UI, ricerca su tutti i file a ogni tasto | **Corretto** (la ricerca in un secondo passo, vedi *Ripresa*) |
| 6.6 | Basso | Verificato sul codice | Toolbar e barra di stato guardano il disco a ogni frame con un editor impostato | **Corretto** |
| 7.1 | Medio | Riprodotto (Windows) | Windows: con Git for Windows Git LFS risulta "non installato" e le funzioni LFS restano spente | **Corretto**, confermato su Windows (con `ucrt64` di Git 2.56) |
| 7.2 | Medio | Dedotto | macOS: aperta dal Dock, l'app non trova i programmi di Homebrew (git-lfs, node degli hook) | **Corretto** (da confermare su macOS) |
| 7.3 | Medio | Riprodotto | Un editor con spazi nel path e degli argomenti, o tra virgolette, non parte | **Corretto** |
| 7.4 | Basso | Riprodotto (Windows) | Windows: il merge tool avviato da un `.cmd` apre una console che resta aperta | **Corretto**, confermato su Windows (anche il terminale) |
| 7.5 | Basso | Riprodotto (Windows) | Windows: aprire una cartella, un file o un link avvia PowerShell ogni volta | **Corretto** (vedi *Ripresa*; da confermare su Windows) |
| 7.6 | Basso | Verificato sul codice | README: per macOS 15+ l'istruzione per aprire l'app la prima volta non vale più | **Corretto** |
| 7.7 | Basso | Riprodotto | Clone da un path Windows (`C:\work\proj`): il nome della cartella è sbagliato | **Corretto** |
| 7.8 | Basso | Riprodotto | Worktree di un branch `nul` o `fix\|bug`: su Windows la cartella proposta non si può creare | **Corretto** |
| 7.9 | Basso | Riprodotto | Fiducia: ogni file della cartella degli hook conta come hook (su Windows sempre) | **Corretto** |
| 7.10 | Basso | Verificato sul codice | Il README chiede Git 2.30, ma *Stash staged* vuole 2.35 | **Corretto** |
| 7.11 | Basso | Dedotto | macOS: aperta dal Dock, il terminale integrato parte senza `LANG` | **Corretto** (da confermare su macOS) |
| 7.12 | Medio | Riprodotto (Windows) | Windows: il merge tool non parte: git non crea la cartella di `--prefix` scritta con `\` | **Corretto** |
| 7.13 | Medio | Riprodotto (Windows) | Windows: *Cancel* aspetta, fino alla sua fine, un processo rimasto senza padre | **Corretto** |
| 7.14 | Medio | Riprodotto (Windows) | I pacchetti non si costruiscono: `cargo about --frozen` vuole i crate di tutte le piattaforme | **Corretto** |
| 7.15 | Basso | Riprodotto (Windows) | Clippy con `-D warnings` fallisce su Windows: 8 errori sotto `cfg` | **Corretto** |
| 7.16 | Basso | Riprodotto (Windows) | Due test falliscono su Windows per come sono scritti | **Corretto** |
| 8.1 | Medio | Riprodotto | *File History* da un commit vecchio: sotto carico la lista resta in cima invece che sul commit | **Corretto** (anche grafo ed editor, Dedotto) |
| 8.2 | Medio | Riprodotto | Il test del portachiavi di sistema cancella tutte le credenziali vere salvate da CtrlGit | **Corretto** |
| 8.3 | Basso | Verificato sul codice | Un test e2e con il nome o il percorso sbagliato passa senza girare | **Corretto** |
| 8.4 | Basso | Verificato sul codice | `app/e2e_tests.rs`: 18.044 righe e 280 test in un file | **Corretto** (diviso per argomento) |
| 8.5 | Basso | Riprodotto | Un test e2e aspetta il nome del branch ma non la fine del lavoro | **Corretto** |
| 8.6 | Basso | Riprodotto | Un test da 177 s su Windows decide la durata della suite | **Corretto in parte** (131 s, poi 119 → 76–83 s, vedi *Terza ripresa*) |
| 8.7 | Basso | Riprodotto | Due test finiscono lasciando un git in esecuzione | **Corretto** (vedi *Terza ripresa*) |
| 8.8 | Basso | Verificato sul codice | L'allocatore che conta l'heap dei benchmark vale per tutti i test di `ctrlgit-ui` | **Corretto** (9.12) |
| 8.9 | Basso | Verificato sul codice | CHANGELOG e `DEVELOPMENT.md`: `\b` nei path di Windows scritto come carattere di controllo | **Corretto** |
| 8.10 | Basso | Verificato sul codice | README, ARCHITECTURE, sei skill ed esempio `bench_syntax` citano ancora `app/e2e_tests.rs` | **Corretto** |
| 8.11 | Basso | Verificato sul codice | *File History*: rubber band spento sempre, non solo nei frame del salto | **Corretto** |
| 8.12 | Basso | Verificato sul codice | Il test del portachiavi fermato a metà lascia voci sotto `CtrlGit-test-<pid>` | **Corretto** |
| 8.13 | Basso | Riprodotto | Windows: *Cancel* termina anche i processi che git lascia vivi apposta (demone fsmonitor) | **Corretto** (vedi *Ripresa*) |
| 9.1 | Medio | Verificato sul codice | Settings, identità git: *Apply* ignora gli errori di `git config` e dice sempre "Updated" | **Corretto** |
| 9.2 | Basso | Verificato sul codice | `app.rs`: 16.932 righe; `ui()` 3.264 e `render_prompt_modal` 2.763 righe in una funzione | **Corretto** (diviso in `app/`, 7 passi) |
| 9.3 | Basso | Verificato sul codice | `ops.rs`: 8.241 righe, 197 funzioni pubbliche di 19 argomenti in un file | **Corretto** (diviso in `ops/`) |
| 9.4 | Basso | Verificato sul codice | `conflict_merge.rs`: 6.433 righe, di cui 2.702 di test | **Corretto** (diviso in `conflict_merge/`) |
| 9.5 | Basso | Verificato sul codice | `settings.rs`: 5.058 righe, 13 sezioni delle Settings in un file | **Corretto** (diviso in `settings/`) |
| 9.6 | Basso | Riprodotto | Codice morto in `ctrlgit-ui`: 7 varianti di azione mai create, 6 funzioni mai chiamate | **Corretto** (*Prune Worktrees* nella palette) |
| 9.7 | Basso | Verificato sul codice | API di `ctrlgit-core`: 7 funzioni pubbliche mai usate, circa 160 `pub` usati solo nel crate | **Corretto in parte** (vedi sotto) |
| 9.8 | Basso | Verificato sul codice | Funzioni copiate: `split_remote_branch`, formato dei byte, helper git dei test | **Corretto** (gli helper dei test del core restano) |
| 9.9 | Basso | Verificato sul codice | 11 commenti di documentazione sopra l'elemento sbagliato | **Corretto** |
| 9.10 | Basso | Verificato sul codice | `ARCHITECTURE.md`: albero dei file incompleto, cache di 8 repository (sono 16), patch delle righe superata | **Corretto** |
| 9.11 | Basso | Verificato sul codice | `DEVELOPMENT.md`: Rust 1.85 (è 1.95), Git 2.30 (è 2.35), CI "a ogni push" | **Corretto** |
| 9.12 | Basso | Verificato sul codice | L'allocatore dei benchmark vale per tutti i test di `ctrlgit-ui` (da 8.8) | **Corretto** (feature `heap-count`) |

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

---

## Fase 2 — Concorrenza e ciclo di vita

Review sul commit `2908fb2`, solo lettura: nessuna correzione. Checklist: skill `performance`
(regole 1, 5 e 6). Le riproduzioni sono test temporanei (`crates/ctrlgit-core/tests/` e un e2e in
`app/e2e_tests.rs`), cancellati dopo l'uso.

### Censimento

- **Thread**: una cinquantina di punti che ne avviano (`thread::spawn`, `Builder::spawn`,
  `thread::scope`). Quelli fissi sono pochi e hanno un proprietario: la coda dei lavori locali
  (`ctrlgit-local-git`), il prefetch, il watcher, gli avatar, l'askpass, i segreti, la sintassi,
  l'allineamento dei diff, i lettori di Compare (al massimo `DIFF_WORKERS` / `PREVIEW_WORKERS`).
  Gli altri sono un thread per richiesta: refresh, diff, dettagli dei commit, azioni git, fetch
  automatico, firme, PR, AI, clone, blame, storia, bisect.
- **Lock**: 34 fra `Mutex`, `RwLock` e `OnceLock` con dentro un lock. Nessun `lock().unwrap()`
  fuori dai test: ognuno usa `unwrap_or_else(|e| e.into_inner())` oppure `if let Ok` / `.ok()?`
  (vedi 2.11). Dove due lock si prendono uno dentro l'altro l'ordine è sempre lo stesso
  (`ALIGN_QUEUE` → `ALIGNED` in `diff_view.rs`, `QUEUE` → store in `syntax.rs`, mai il contrario):
  **nessun deadlock fra lock**.
- **Canali legati al repository**: l'app ha un solo repository aperto alla volta (le tab sono
  un elenco di path; cambiare tab chiama `open_repository_now`). Tutti i canali dei risultati
  controllano il repository (`root != self.repo_root`) e, dove serve, un'epoca o un id di
  richiesta: refresh (`refresh_epoch`), pagine del grafo (`graph_rows_epoch`), Compare
  (`compare_epoch`), diff, dettagli, blame, bisect, storia (id di richiesta). I risultati di un
  lavoro partito in un altro repository vengono riportati nella barra di stato con il nome del
  repository (azioni git, coda locale, merge tool) o tenuti per il ritorno (messaggio AI). **Non ho
  trovato risultati scritti nel repository sbagliato.**
- **Cache**: `inproc_cache` (256 MB, per uso), layout dei diff e dei file (`code_view::cached`,
  16 voci e 64 MB per slot), sintassi (12 documenti), allineamenti (16), diff di Compare
  (`DIFF_MEMORY_BUDGET`), texture degli avatar (512). Tutte con un limite; quelle delle viste sono
  liberate alla chiusura (`release_compare_memory`, `release_diff_layouts`...). Fa eccezione il
  pool dei repository gix (2.5).
- **Annullamento**: clone (`cancel`, e `on_exit` lo ferma), storia di un file, risoluzione AI dei
  conflitti, richieste forge e AI (`run_stoppable` con timeout) si possono fermare. Fetch, push,
  pull e i comandi LFS no (2.6).

### 2.1 — Un comando git con molto stdin si blocca per sempre: il reword di un commit vecchio blocca la coda · Alto

**Dove**: `git/exec.rs:611` (`git_exec_raw` scrive tutto lo stdin, poi `wait_with_output` alla riga
614 legge stdout). Chiamanti a rischio: `ops.rs:4511` (`read_commit_objects`, `git cat-file
--batch` con un id per riga), `ops.rs:4627` (`hash-object --stdin-paths`), `mergetool.rs:368`
(`check-attr -z --stdin`). Il reword gira sulla coda dei lavori locali (`app.rs:13204`).

**Cosa succede**: un comando che risponde riga per riga mentre legge lo stdin riempie la pipe di
stdout (64 KB su Linux) prima che CtrlGit abbia finito di scrivere lo stdin. Git aspetta che
qualcuno legga stdout, CtrlGit aspetta che git legga stdin: nessuno dei due va avanti. Il reword
di un commit con circa 2.000 commit dopo di lui si ferma in `cat-file --batch`; il thread
`ctrlgit-local-git` resta bloccato, e con lui ogni lavoro accodato dopo (stage, commit, discard,
checkout...). La barra di stato mostra "Rewording commit…" per sempre, chiudere l'app chiede
conferma perché "A Git command is still running". Non si perdono dati: il blocco arriva prima di
scrivere oggetti o ref. `run_stoppable` (AI, forge) non ha il problema perché scrive lo stdin in
un thread a parte.

**Riproduzione** (test temporaneo): un repository creato con `git fast-import` con N commit
lineari, `ops::reword_commit` sul primo, in un thread con timeout. 200, 500, 1.000 e 1.500
commit: finisce. **2.000, 3.000 e 4.000: bloccato** (fermo dopo 15 s e 60 s, ultimo comando
nel log `git cat-file --batch`).

**Correzione proposta**: in `git_exec_raw` scrivere lo stdin in un thread (o `thread::scope`) e
leggere stdout e stderr insieme, come fa già `run_stoppable`. Così si correggono tutti i chiamanti
in un punto.

**Test**: `reword_commit` su un commit con 3.000 discendenti finisce e il messaggio cambia; un
unit test in `exec.rs` con `cat-file --batch` di 5.000 id.

### 2.2 — Lavori locali e azioni git girano insieme; un `index.lock` vivo viene proposto come da rimuovere · Medio

**Dove**: `app.rs:4941` (`queue_local_job` non guarda `git_action_running`), `app.rs:4861` (le
azioni git guardano solo sé stesse), `app.rs:8081` e `8513` (un errore di lock propone
`offer_stale_lock_removal`), `ops.rs:1849` (`STALE_LOCK_AGE` = 30 s, con il commento "git holds
one for the moment it writes the index or HEAD, never for this long").

**Cosa succede**: le operazioni passano da due code indipendenti: le azioni git (pull, push,
fetch, apply/pop stash, continue) un thread alla volta, i lavori locali (stage, commit, discard,
checkout, reword...) sul thread `ctrlgit-local-git`. Durante un pull si può cliccare *Stage* e i
due git girano insieme sullo stesso repository. Anche alcune scritture partono dal thread UI
(2.8). Git tiene `index.lock` per **tutta** la durata di checkout, merge, reset e di `commit -a`
con i suoi hook, compreso lo smudge LFS durante il checkout: con un pull LFS di qualche GB, o un
hook `pre-commit` che lancia i test, il lock vive minuti. Il secondo comando fallisce con
"Unable to create '.git/index.lock': File exists", l'app vede un errore di lock e, se il lock ha
più di 30 secondi, apre **Remove Git Lock File** dicendo "A Git command was stopped midway". Se
l'utente conferma, il lock del git ancora vivo viene cancellato: quel git non riesce più a
scrivere l'indice ("unable to write new index file") e lascia working tree e indice disallineati,
o un terzo comando prende il lock nel frattempo. L'app sa che un suo comando sta girando, ma non
lo usa.

**Riproduzione** (test temporaneo): `git commit -qam slow` con un hook `pre-commit` che dorme 40 s,
avviato fuori dall'app; dopo 32 s, con git ancora vivo, `ops::stale_lock_file` restituisce
`Some(".git/index.lock", 32s)` e `ops::stage_files` fallisce con "Unable to create
'…/index.lock': File exists. Another git process seems to be running".

**Correzione proposta**:
1. una sola coda per le scritture: i lavori locali aspettano la fine dell'azione git (o
   vengono rifiutati con "A Git operation is already running"), e viceversa; le scritture del
   thread UI passano dalla coda (2.8);
2. non proporre la rimozione del lock mentre un comando avviato da CtrlGit è in corso
   (`git_action_running`, `local_jobs_pending > 0`, fetch automatico);
3. il testo del dialogo non afferma che il comando è stato interrotto: "Un altro programma Git
   potrebbe essere ancora al lavoro"; il commento di `STALE_LOCK_AGE` va corretto.

**Test**: e2e con un'azione git lunga (un hook o un `uploadpack` che dorme, repository fidato):
*Stage* durante l'azione non avvia `git add` finché l'azione non finisce; con un lock di 40 s e
un'azione in corso il dialogo non compare.

### 2.3 — Nella modalità modifica di Compare un file non modificabile viene riletto per intero a ogni frame · Medio

**Dove**: `app/compare_view.rs:2191` (ramo `None` dell'editor) e
`inspector/code_editor.rs:66` (`CodeEditor::open`).

**Cosa succede**: quando il file scelto con *Edit File* non si può aprire (non UTF-8, binario,
più di 1 MB), il pannello, per spiegare il motivo, chiama `Path::exists` e `CodeEditor::open` a
**ogni frame**. `open` legge tutto il file con `fs::read` prima di controllare la dimensione:
un file di 200 MB viene letto 60 volte al secondo finché il pannello resta aperto (egui ridisegna
a ogni movimento del mouse). Viola la regola 1 della skill `performance`; su Windows ogni
apertura passa dall'antivirus. Anche fuori dal frame, aprire un file enorme per poi rifiutarlo lo
legge tutto in memoria.

**Riproduzione** (e2e temporaneo): fixture, *Compare*, clic su `a.txt`, il file su disco diventa
`\xff\xfe…` (non UTF-8), *Edit File*: compare "'a.txt' is not UTF-8 text". Poi, senza nessun
evento, il file diventa 3 MB di testo e si esegue un frame: il messaggio diventa "too large to
edit here", quindi il frame ha riletto il file (1,5 ms in debug su Linux con il file in cache,
lineare con la dimensione).

**Correzione proposta**: tenere l'errore di apertura insieme alla modalità modifica (calcolato
una volta in `compare_edit`, ricalcolato al refresh o al clic); in `CodeEditor::open` controllare
`metadata().len()` prima di leggere.

**Test**: l'e2e della riproduzione, rovesciato: dopo il cambio del file il messaggio resta quello
di prima finché non c'è un refresh; un unit test che `open` di un file oltre il limite non lo
legge (file sparso da 2 GB, istantaneo).

### 2.4 — Un panic in un thread in background lascia l'app ferma su "in corso" · Medio

**Dove**: `app.rs:5762` (refresh: `is_refreshing` torna `false` solo quando arriva il risultato),
`app.rs:4872` (azione git: `git_action_running`), `app.rs:1195` (coda locale:
`local_jobs_pending`), `app/compare_view.rs:229` (`read_queue`: `workers` e `reading`);
`apps/ctrlgit/src/main.rs:39` (l'hook dei panic scrive il crash log e lascia continuare).

**Cosa succede**: il panic di un thread non ferma l'app, ma il messaggio che chiudeva il lavoro
non arriva mai:
- refresh: `is_refreshing` resta vero; `start_refresh` e il refresh periodico non partono più.
  L'app smette di aggiornarsi senza dirlo, finché un'azione git o un cambio di tab non azzera il
  flag;
- azione git: ogni azione successiva risponde "A Git operation is already running" fino al
  riavvio;
- coda locale: il thread muore, i lavori successivi rispondono "Could not start…",
  `local_jobs_pending` non torna a zero (ridisegno ogni 100 ms per sempre, conferma all'uscita);
- lettore di Compare: `workers` non scende e il file resta in `reading`; dopo
  `DIFF_WORKERS` panic Compare non legge più diff, e quel file non viene più richiesto.

L'unico segno è `ctrlgit_crash.log` nella cartella temporanea, sovrascritto al panic seguente.
Quanto sia probabile dipende dagli `unwrap` della fase 3 (131 in `ops.rs`).

**Correzione proposta**: un piccolo helper `spawn_reporting(name, job, on_panic)` che esegue il
lavoro dentro `catch_unwind` (o una guardia con `Drop`) e manda comunque il messaggio di fine,
con un errore "internal error, see the crash log"; usarlo per refresh, azioni git, coda locale e
lettori. La coda locale continua con il lavoro seguente.

**Test**: unit test dell'helper (un job che va in panic manda l'errore); e2e con un'azione git
che va in panic: la barra di stato mostra l'errore e un'altra azione parte.

### 2.5 — Il pool dei repository gix non ha un proprietario: i repository chiusi tengono handle e cache · Medio

**Dove**: `git/inproc.rs:75` (`REPOS`), `inproc.rs:123` (`open`), `inproc.rs:185`
(`release_idle_handles`, chiamata solo da `release_compare_memory`,
`app/compare_view.rs:737`).

**Cosa succede**:
- ogni repository letto in process resta in `REPOS` fino all'uscita, con il suo
  `ThreadSafeRepository` e fino a `IDLE_HANDLES` (3) handle, ognuno con fino a 96 MB di cache
  (`PACK_CACHE_BYTES + OBJECT_CACHE_BYTES`). Chiudere una tab o cambiarla non libera niente;
  `release_idle_handles` ne lascia comunque uno per repository. Dopo una giornata passata fra
  dieci repository grandi la memoria può arrivare a qualche GB per repository che nessuno mostra
  (regola 6: "Memory a closed view keeps ~0");
- `open` tiene il lock globale di `REPOS` mentre apre un repository nuovo
  (`ThreadSafeRepository::open` legge tutta la configurazione, `system_config_files`): la prima
  lettura di un repository lento (disco di rete) ferma tutte le letture in process di tutti i
  repository, prefetch e refresh compresi.

**Correzione proposta**: `inproc::forget_repository(root)` (toglie la voce da `REPOS` e le voci di
`inproc_cache` di quel root), chiamata quando si lascia un repository (`open_repository_now` sul
precedente, `close_repo_tab_confirmed`); `release_idle_handles` anche quando la finestra perde il
focus a lungo. In `open`, aprire fuori dal lock e inserire dopo (se due thread aprono insieme,
vince il primo).

**Test**: un test del core che apre tre repository, chiama `forget_repository` su due e controlla
(con un contatore `pub(crate)` per i test) che ne resti uno; il benchmark `live_mb` dopo aver
cambiato tab.

### 2.6 — Fetch, push, pull e LFS non si possono annullare, e un'azione blocca tutte le tab · Medio

**Dove**: `app.rs:4857` (`run_git_action_async`: nessun `cancel`), `git/exec.rs:614`
(`wait_with_output` senza timeout), `app.rs:6301` (`running_work`); `git_action_running` non
viene azzerato da `open_repository_now`.

**Cosa succede**: un push verso un server lento, un pull LFS di molti GB o un ssh che aspetta una
rete che non risponde non hanno un bottone *Cancel*. Finché non finiscono, ogni altra azione git
risponde "A Git operation is already running" **in ogni tab**, anche in un altro repository. Il
solo modo di fermarli è chiudere l'app, che avvisa che "Quitting now stops Git midway". Il clone,
invece, si annulla (`clone_repository_with_progress` con `cancel`). GitHub Desktop, Fork e
GitKraken permettono di annullare fetch e push.

**Correzione proposta**: le azioni di rete (fetch, pull, push, comandi LFS) con `git_exec_stream`
o un `run_stoppable` senza timeout e un `cancel` legato a un bottone *Cancel* accanto alla barra
di avanzamento (`render_git_action_toolbar`); fermare l'albero dei processi (git, ssh,
git-lfs) come fa `stop_process_tree`. Il flag "azione in corso" per repository, così un push in A
non blocca un fetch in B (insieme a 2.2: la coda delle scritture è per repository).

**Test**: e2e con un remote `file://` il cui `uploadpack` dorme 30 s: *Cancel* ferma il fetch in
meno di un secondo, nessun processo resta vivo, la barra di stato dice "Fetch cancelled"; un
fetch in un'altra tab parte mentre il primo gira.

### 2.7 — Un thread per ogni diff e dettaglio richiesto: con i tasti freccia si accumulano · Medio

**Dove**: `app.rs:4913` (`request_file_diff`), `app.rs:5119` (`request_commit_detail`).

**Cosa succede**: ogni file o commit selezionato avvia un thread nuovo, e le letture precedenti
non vengono fermate: il risultato vecchio viene solo scartato all'arrivo (`diff_request_id`,
`commit_detail_request_id`). Tenendo premuta la freccia giù su un grafo di 30.000 commit (30
ripetizioni al secondo) o su una lista di file con diff grandi, decine di letture girano insieme,
ognuna con il suo handle gix e le sue cache (fino a 96 MB), e rallentano proprio la lettura
dell'ultima selezione, l'unica che serve. La regola 5 della skill chiede una coda riscritta dalla
vista e pochi lettori fissi, come `compare_view::DiffQueue`. Le cache del core e il prefetch
evitano il costo per i file già letti, non per quelli nuovi.

**Correzione proposta**: un lettore fisso (o due) per diff e dettagli, con una coda che tiene solo
l'ultima richiesta (come `prefetch`, con una generazione che fa saltare le letture superate);
riusare `DiffQueue` con capacità 1.

**Test**: e2e che preme 50 volte la freccia giù sulla lista dei file e controlla che i processi git
e i thread `ctrlgit-diff` vivi non superino 2, e che il diff mostrato sia quello dell'ultimo file.

### 2.8 — Comandi git e accessi al disco sul thread UI nei gestori dei clic · Basso

**Dove** (non a ogni frame, ma bloccanti al clic):
- `app.rs:4234`, `4366`, `5017` → `reword_impact` (`ops.rs:4401`): `git rev-list --count` più
  `git branch -r --contains <hash>`, che su un repository grande con molti branch remoti costa
  secondi, all'apertura del dialogo *Reword* e della pianificazione di uno squash;
- `app.rs:6405` → `trust::commands_run_by`: `git config --list --includes` e l'elenco degli hook
  alla prima apertura di ogni repository nella sessione; `app.rs:6533`
  (`is_commit_gpgsign_enabled`) e `save_config` a ogni cambio di tab;
- scritture: `app.rs:3681` (`mark_conflicts_resolved`), `3748` (`restart_conflict_resolution`),
  `4046` (`rerere_set_enabled`), `4179` e `4146` (`mark_conflict_resolved`, anche per un altro
  repository), `10592`–`10597` (`resolve_conflict_with_side/base`): girano mentre la coda locale
  può scrivere nello stesso repository (2.2);
- letture: `app.rs:1842` (`file_at_revision`), `5223` (`get_file_bytes`), `4222`/`4284`
  (`commit_message`), `4248`, `4260`, `4309`, `4340` (piani di cherry-pick, rebase, merge),
  `app/reflog_view.rs:106` (`read_reflog` di 1.000 voci), e
  `get_unresolved_conflict_paths` in vari punti.

**Cosa succede**: 40 ms per processo qui, 100 ms–1 s sotto un antivirus aziendale: il clic
blocca la finestra (la regola 5 dice "Never block the UI thread on git or disk").

**Correzione proposta**: per le scritture, la coda locale (`queue_local_job`); per le letture
che aprono un dialogo, aprirlo subito con "…" e completare il dato con un thread
(`reword_impact` in particolare). Le letture già in process (in-process attivo) possono restare.

**Test**: per ciascun gestore spostato, l'e2e esistente più un controllo che il frame del clic
non avvia processi git (`git_commands_since` contato prima e dopo il solo frame del clic).

### 2.9 — Il dialogo Clone controlla la cartella di destinazione a ogni frame · Basso

**Dove**: `modals/clone_repo.rs:322` → `destination_problem` (`clone_repo.rs:145`).

**Cosa succede**: finché il dialogo è aperto, e anche durante il clone, ogni frame fa fino a
quattro accessi al disco (`is_dir` del padre, `is_file` e `is_dir` della destinazione,
`read_dir`). Durante il clone la cartella cresce e `read_dir` la riapre a ogni ridisegno della
barra di avanzamento. Con un percorso di rete che non risponde (`\\server\share` su Windows,
NFS staccato) ogni frame aspetta il timeout del sistema: la finestra si blocca mentre si scrive
il percorso. (Il caso di rete è dedotto; gli accessi per frame sono verificati sul codice.)

**Correzione proposta**: calcolare `destination_problem` solo quando cambiano i due campi (come
fa `settings.rs:1808` per il path di git, "One file system probe per edit, not per frame"), su un
thread se il percorso è di rete, e non durante il clone.

**Test**: unit test del modal: dieci render senza modifiche fanno un solo controllo (con un
contatore o una funzione di controllo iniettata).

### 2.10 — Un refresh partito prima di un lavoro locale viene mostrato dopo · Basso

**Dove**: `app.rs:8093` (alla fine della coda locale `refresh_state()`, senza
`drop_refresh_in_flight`), `app.rs:5738` (`start_refresh` con un refresh in corso segna solo
`pending_full_refresh`), `app.rs:8334` (il risultato in arrivo ha ancora l'epoca giusta).

**Cosa succede**: le azioni git scartano il refresh in corso (`refresh_after_git_action` →
`drop_refresh_in_flight`), la coda locale no. Se un refresh periodico o del watcher legge lo
stato mentre `git add` o `git commit` lavorano, il suo risultato arriva dopo la fine del lavoro e
viene applicato: per la durata di un refresh l'app mostra il file ancora non in stage o il
commit non ancora fatto, e richiede il diff del lato sbagliato
(`refresh_selected_working_diff`). Poi il refresh in attesa corregge. È uno sfarfallio, ma un clic
in quel momento agisce su uno stato vecchio.

**Correzione proposta**: alla fine della coda locale lo stesso trattamento delle azioni git:
`drop_refresh_in_flight()` prima di `refresh_state()`.

**Test**: e2e che avvia un refresh, completa uno stage prima che arrivi e controlla che lo stato
applicato sia quello dopo lo stage (il risultato del vecchio refresh viene scartato per epoca).

### 2.11 — Lock avvelenati: niente panic, ma alcune funzioni si spengono in silenzio · Basso

**Dove**: `git/inproc.rs:128` (`REPOS.lock().map_err(err)?`), `inproc.rs:431` (`ASKED`),
`git/inproc_cache.rs:124` (`.lock().ok()?`), `app/compare_view.rs:131` e `237`
(`DiffQueue`), `askpass.rs:384`, `433` e `693` (`ACTIVE`), `ops.rs:5430`.

**Cosa succede**: nessun lock fa `unwrap`, quindi un lock avvelenato non fa crollare l'app. Ma
dove il codice risponde con `if let Ok … else return` o `.ok()?`, dopo un panic con quel lock
preso la funzione resta spenta per tutta la sessione, senza messaggi: tutte le letture in process
ripiegano su git (più lente), la cache non salva più niente, Compare non legge più diff,
l'askpass non riceve più le domande di git (i push con password falliscono). Il rischio concreto
è basso: l'unico lock preso durante lavoro che può andare in panic è `REPOS` mentre gix apre un
repository (2.5).

**Correzione proposta**: lo stesso schema ovunque, `lock().unwrap_or_else(PoisonError::into_inner)`
(lo stato protetto resta coerente in tutti questi casi: mappe e code), e niente lavoro pesante
sotto lock (2.5).

**Test**: unit test per `inproc` e `DiffQueue`: avvelenare il lock in un thread che va in panic,
poi la lettura successiva funziona.

### 2.12 — Il watcher si sveglia ogni 100 ms per sempre · Basso

**Dove**: `watcher.rs:56` (ciclo con `try_recv` e `sleep(100 ms)`); `app.rs:7982` ignora il root
del messaggio.

**Cosa succede**: il thread del watcher fa 10 risvegli al secondo anche quando non succede niente,
per tutta la vita dell'app (su un portatile a batteria conta). Quando si cambia repository il
vecchio thread vede `shutdown` entro 100 ms, e un evento del vecchio repository mandato in
quella finestra fa partire un refresh del nuovo: innocuo (un refresh in più).

**Correzione proposta**: `event_rx.recv_timeout(...)` con il tempo che manca alla fine del debounce
(o bloccante quando non ce n'è uno), uscendo quando il canale si chiude: con il `watcher` dentro il
thread, far cadere `WatcherHandle` può chiudere direttamente il canale. In `logic()` scartare i
messaggi con un root diverso da quello aperto.

**Test**: un unit test che il thread finisce entro poco dopo il drop dell'handle; l'esistente
`only_history_files_trigger_a_refresh`.

### Note

- **Prefetch e refresh contro le operazioni**: il prefetch legge solo in process (nessun
  `index.lock`); il refresh con git usa `GIT_OPTIONAL_LOCKS=0` per i comandi di sola lettura
  (`exec.rs:469`), quindi non prende il lock dell'indice mentre l'utente fa stage o commit.
- **Fetch automatico**: non parte durante un'azione git (`app.rs:5886`), ma un *Pull* cliccato
  durante un fetch automatico parte comunque: due `git fetch` sullo stesso repository possono
  fallire con "cannot lock ref". Rientra nella coda unica di 2.2.
- **Thread del grafo, firme, PR, AI**: legati al repository e scartati se non corrisponde; la
  generazione del messaggio AI non si annulla, ma ha i timeout di `run_stoppable` e un cambio di
  tab conserva il risultato per il ritorno.

### Correzioni applicate (fase 2)

| Punto | Cosa è cambiato | Test |
| :--- | :--- | :--- |
| 2.1 | `git_exec_raw` passa da `wait_for_output`: lo stdin è scritto da un thread mentre altri due leggono stdout e stderr, così git e CtrlGit non si aspettano più a vicenda. | `reword_long_history.rs` (reword di un commit con 2.999 commit dopo: finisce, il messaggio cambia, i commit sono 3.000); `a_command_answering_while_it_reads_gets_all_its_input_and_gives_all_its_output` (`cat-file --batch` con 5.000 id) |
| 2.2 | Nuovo `app/repo_work.rs`: un worker dei lavori locali **per repository** e un lock di scrittura per repository (`WriteLocks`), preso da lavori locali, azioni git e fetch automatico. Le scritture brevi rimaste sul thread UI (Mark resolved, *Use this version*, Restart conflicts, rerere, merge tool) lo prendono con `try_lock` e, se il repository è occupato, rinunciano con un messaggio. `offer_stale_lock_removal` non propone niente mentre CtrlGit scrive nel repository; il testo del dialogo dice che un altro programma Git potrebbe essere ancora al lavoro; corretto il commento di `STALE_LOCK_AGE`. | e2e `e2e_a_local_job_waits_for_the_write_running_in_its_repository` (con il lock preso, lo stage aspetta e il lock non viene proposto; poi lo stage avviene) |
| 2.3 | L'errore della modalità modifica di Compare è calcolato una volta (`compare_edit_error`, azzerato al clic e a ogni refresh); `CodeEditor::open` guarda la dimensione con `metadata` prima di leggere. | e2e `e2e_compare_edit_mode_reads_a_file_it_cannot_edit_once`; `a_file_too_large_to_edit_is_not_read` (file sparso da 2 GB, meno di 500 ms) |
| 2.4 | `repo_work::run_caught` (`catch_unwind`): refresh, azioni git, lavori locali, lettori di Compare (con una risposta "vuota" come per un errore di git) e lettori di diff e dettagli rispondono anche dopo un panic, con "CtrlGit hit an internal error (…); details are in ctrlgit_crash.log". La coda locale continua con il lavoro seguente. | `a_panic_becomes_an_error_naming_it`, `a_job_after_a_panicking_one_still_runs_and_cancel_fails_the_queued_ones`, e2e `e2e_a_panic_in_a_background_job_is_reported_and_work_goes_on`, `a_panicking_read_lets_the_next_one_run` |
| 2.5 | `inproc::forget_repository` (voce di `REPOS` e letture di `inproc_cache` di quel repository), chiamata quando si lascia un repository o si chiude la sua tab. `inproc::open` apre un repository nuovo fuori dal lock globale e lo inserisce dopo (vince il primo). | `tests/inproc_pool.rs` (tre repository, due dimenticati, riletti dopo) |
| 2.6 | `exec::cancellable(flag, f)`: ogni comando git avviato da `f` sul suo thread si ferma quando il flag è impostato (gruppo di processi proprio, `SIGTERM` e dopo 2 s `SIGKILL`; su Windows `taskkill /T /F`) e i successivi falliscono subito con `GIT_CANCELLED`. Ogni scrittura gira con il flag del suo repository; **Cancel** nella barra delle azioni git (con spinner e nome del comando) lo imposta. `git_action_running` è diventato `git_actions` per repository: un push in A non blocca più un fetch in B. | `a_cancellable_command_stops_with_what_it_started_and_the_next_ones_never_start`; e2e `e2e_cancel_stops_the_git_action_running` (Cancel ferma un'azione che dorme 30 s, "Fetch cancelled", l'azione dopo funziona) |
| 2.7 | `app/latest.rs`: `LatestReader`, un thread e al massimo una richiesta in attesa, che una richiesta nuova sostituisce; usato per i diff (`request_file_diff`) e i dettagli dei commit (`request_commit_detail`). | `only_the_newest_request_waiting_is_read`; e2e `e2e_holding_an_arrow_key_reads_one_commit_at_a_time` (50 frecce: mai più di una lettura e una in attesa, mostrato l'ultimo commit) |
| 2.8 | `reword_impact` del dialogo *Reword* in un thread (`RewordScope::Reading`: spinner, *Rewrite Commit* disattivato finché non si sa se i commit sono pubblicati); le scritture brevi del thread UI prendono il lock (2.2). | e2e `e2e_graph_rewords_an_older_commit_through_a_rebase` (aspetta la risposta) |
| 2.9 | `checked_destination_problem`: il disco si guarda quando cambiano cartella o nome, quando il dialogo si apre e dopo un clone fallito; mai durante il clone. | `the_destination_is_looked_at_when_it_changes_not_every_frame` |
| 2.10 | Alla fine della coda di un repository `drop_refresh_in_flight()` prima di `refresh_state()`. | e2e `e2e_a_refresh_started_before_a_local_job_finished_is_not_shown` |
| 2.11 | `unwrap_or_else(PoisonError::into_inner)` per i lock di `inproc` (pool, configurazione di sistema, git scelto), `inproc_cache`, `exec` (log dei comandi, git scelto), `askpass`, `mergetool`, la disponibilità dell'editor (`ops`, che da avvelenata cercava nel PATH a ogni frame) e `DiffQueue`. | `the_pool_still_serves_after_a_panic_poisoned_its_lock` |
| 2.12 | Il thread del watcher dorme fino al prossimo evento o alla fine del debounce (`recv_timeout`); `WatcherHandle` possiede il watcher `notify`, quindi lasciarlo chiude il canale e il thread finisce. `logic()` ignora i messaggi di un altro repository. | `a_change_is_said_once_and_the_thread_ends_with_its_handle` |

**Restano** (2.8, accettati): sul thread UI restano il controllo di fiducia all'apertura di un
repository (una volta per sessione, prima di leggere qualunque cosa: è il suo scopo), il salvataggio
di un conflitto e il *Mark resolved* del risolutore con editor esterno (un `git add`, senza lock:
lo stato preso in prestito dal dialogo non permette `try_lock` lì), le letture al clic
(`file_at_revision`, `commit_message`, i piani di cherry-pick e rebase, il reflog) e
`reword_impact` per lo squash e la spunta *Amend*. Su Windows l'annullamento resta forzato
(`taskkill /F`): un git fermato lì può lasciare un lock, che l'app poi propone di rimuovere. Gli
altri lock dell'interfaccia (avatar, layout, avanzamento del clone) ignorano ancora un
avvelenamento, senza conseguenze oltre la funzione stessa.

## Fase 3 — Robustezza e panic

Review sul commit `adb9bf0`; le correzioni sono in fondo alla sezione. Le riproduzioni sono test temporanei
(quattro in `crates/ctrlgit-core/tests/` e due e2e in `app/e2e_tests.rs`), cancellati dopo l'uso.

Da ricordare: dopo la fase 2 (2.4) un panic in un thread in background diventa un errore nella
barra di stato. Un panic **sul thread dell'interfaccia** invece chiude l'app: per questo i punti
3.1 e 3.2 sono alti.

### Censimento

- **`unwrap`/`expect`/`panic!`/`unreachable!` fuori dai test: 31.** Il piano ne contava centinaia
  (131 solo in `ops.rs`), ma quasi tutti erano nei moduli di test. Tutti e 31 sono sicuri:
  - 11 `join().unwrap()` in `repo.rs:365` e 1 in `git/parse.rs:951`, dentro `thread::scope`:
    riportano al thread del refresh il panic di un thread figlio, e lì lo prende `run_caught`
    (2.4);
  - invarianti scritte accanto: `exec.rs:238` (il ciclo finisce solo con lo stato),
    `inproc.rs:88` (l'handle c'è fino al drop), `ops.rs:5828` (stderr è in pipe),
    `repo_work.rs:102` (appena creato), 8 `expect("not empty")` in `inline_diff.rs` (vettori che
    partono con un elemento), `app.rs:8042` e `file_tree.rs:885` (dopo un controllo sulla
    lunghezza), `branch_tree.rs:67` (la cartella appena trovata o inserita);
  - `unreachable!` dopo un `match` che ha già escluso il caso: `repo.rs:412`, `forge.rs:1365`;
  - `fit.rs:301` (`chip`): andrebbe in panic in una riga larga meno di 48 px; l'unico chiamante è
    l'inspector, largo almeno 200 px (`app.rs:10385`). Sicuro oggi, fragile domani (3.8);
  - `apps/ctrlgit/build.rs:16`: solo in compilazione.
- **Slicing**: 253 righe con `[a..b]` fuori dai test, lette una per una. Quasi tutte tagliano su
  un carattere ASCII trovato con `find` o su un hash esadecimale (`hash[..7]`). Il cursore dei
  diff e dei file si muove sempre carattere per carattere (`code_view.rs:1194–1222`). I problemi
  sono un indice in byte usato come indice in caratteri (3.2), uno stato vecchio applicato a un
  testo nuovo (3.1) e l'output di git malformato (3.6).
- **Sottrazioni** (`len() - 1` e simili, 50): tutte con un controllo prima.
- **Parser**: 39 funzioni pubbliche che leggono testo (output di git, diff, conflitti, ricerca,
  config, risposte AI) provate con 40.000 input casuali, più gli stessi input troncati. Tre vanno
  in panic: `fuzzy_match` (3.2), `parse_status` e `parse_diff_stat` (3.6).

| # | Gravità | Stato | Punto |
| :--- | :--- | :--- | :--- |
| 3.1 | Alto | Riprodotto | Il cursore nel diff resta dopo che il refresh rilegge il file: l'app va in panic |
| 3.2 | Alto | Riprodotto | *Go to file* va in panic con cartelle dal nome non latino (`日本語/a.rs`) |
| 3.3 | Medio | Riprodotto | `config.json` illeggibile: impostazioni azzerate senza avviso; se non è UTF-8, senza backup |
| 3.4 | Medio | Riprodotto (core) | Nessun limite alla dimensione di un diff: un file di testo da 300 MB costa più di 600 MB |
| 3.5 | Basso | Riprodotto | Un nome di file non UTF-8 si vede come `caf�.txt` e le azioni sul file falliscono |
| 3.6 | Basso | Riprodotto | `parse_status` e `parse_diff_stat` tagliano per byte: panic con output malformato |
| 3.7 | Basso | Riprodotto | `config.json` di una versione futura: al salvataggio torna alla versione 3 |
| 3.8 | Basso | Verificato sul codice | `fit::chip` va in panic se un giorno la riga è stretta |

### 3.1 — Il cursore nel diff resta dopo che il refresh rilegge il file: l'app va in panic · Alto

**Dove**: `app.rs:6084` (`refresh_selected_working_diff`: rilegge il diff del file selezionato e
azzera la selezione solo se il file è passato fra Staged e Unstaged, riga 6140);
`inspector/diff_view.rs:1224` (`span`: indice senza controllo); `inspector/code_view.rs:1195` e
`1210` (frecce); `diff_view.rs:2630` e `2658` (cursore tenuto in vista).

**Cosa succede**: la selezione del testo (`TextPos`: riga e byte) appartiene al diff su cui è stata
fatta. Quando il file cambia sul disco (un editor lo salva, il watcher fa partire il refresh), il
refresh rilegge il diff ma la selezione resta. Se il diff nuovo ha meno righe, il frame dopo va in
panic mentre disegna (`index out of bounds: the len is 7 but the index is 13`): **l'app si chiude
senza che l'utente tocchi niente**. Se la riga ha lo stesso indice ma caratteri diversi, il byte
del cursore può cadere a metà di un carattere: il primo tasto freccia va in panic (`end byte index
7 is not a char boundary; it is inside 'è'`). Lo scenario è comune: si clicca nel diff per leggere,
si corregge il file nell'editor, si salva.

Le righe scelte per lo stage (`selected_lines`) restano allo stesso modo: dopo il cambiamento
indicano altre righe (Dedotto; l'evidenziazione si sposta, quindi si vede).

**Riproduzione** (e2e temporanei):
1. file di 30 righe, modificate la prima e l'ultima; diff aperto, clic sull'ultima riga
   (cursore riga 13, byte 22); il file viene riscritto con una sola modifica nella prima riga;
   `refresh_state()`: panic in `paint_rows` → `span` appena arriva il diff nuovo;
2. cursore al byte 7 di `+abcdefghijklmnop`; la riga diventa `+èèèèèèèèèèèèèèèè`; refresh,
   freccia a sinistra: panic in `handle_keys`.

**Correzione proposta**: due livelli.
1. In `refresh_selected_working_diff` (e dovunque arrivi un testo diverso per la stessa vista)
   azzerare la selezione quando il testo nuovo è diverso dal vecchio, come fa già
   `reload_open_diff`.
2. Difesa in `code_view`: prima di usarla, una selezione viene portata dentro il documento (riga
   minore di `line_count`, byte al più la lunghezza e su un confine di carattere). Così anche
   blame, storia e Compare, che usano lo stesso codice, sono protetti.

**Test**: i due e2e qui sopra, che non vanno più in panic (il primo: la selezione è vuota dopo il
refresh); un unit test della funzione che porta la selezione dentro il documento.

### 3.2 — *Go to file* va in panic con cartelle dal nome non latino · Alto

**Dove**: `fuzzy.rs:37` (`basename_idx` è un indice in **byte** di `text`), usato alle righe 38,
58 e 99 come indice in **caratteri** di `text_lower`; `fuzzy.rs:102` e `110` (`text_chars`
indicizzato con la posizione in `text_lower`). Chiamante: `modals/command_palette.rs:383`, sul
thread dell'interfaccia, con i path di `ls-files -z` (UTF-8 vero, `ops.rs:5008`).

**Cosa succede**: per `日本語/a.rs` l'ultimo `/` è al byte 9, ma il testo ha 7 caratteri:
`text_lower[10..]` va oltre la fine e l'app si chiude mentre si scrive nella palette. Basta una
cartella con nome cinese, giapponese o coreano e un nome di file corto. Con nomi cirillici o
accentati non va in panic ma calcola male il nome del file (il punteggio "nel nome del file" è
sbagliato). Un secondo caso più raro: `to_lowercase` può allungare il testo (`İ` diventa due
caratteri), e allora `text_chars[t_idx]` va oltre la fine.

**Riproduzione**: `fuzzy_match("a", "日本語/a.rs")` → panic a `fuzzy.rs:38`.
`fuzzy_match("rea", "документы/readme.md")` → nessun panic, ma il nome del file non viene
riconosciuto.

**Correzione proposta**: lavorare solo su caratteri: calcolare `basename_idx` come numero di
caratteri prima dell'ultimo separatore, e confrontare `pat_lower` con un `text_lower` costruito
carattere per carattere (`c.to_lowercase().next()`) così che abbia la stessa lunghezza di
`text_chars`.

**Test**: unit test in `fuzzy.rs` con `日本語/a.rs`, `документы/readme.md` (il nome del file vince
sul path) e `İİİİİİİİt`; nessun panic, punteggi coerenti con i casi ASCII.

### 3.3 — `config.json` illeggibile: impostazioni azzerate senza avviso · Medio

**Dove**: `config.rs:1405` (`load_config`), `config.rs:1425`.

**Cosa succede**:
- un file che non è JSON valido (troncato, modificato a mano) viene letto come impostazioni di
  default. Il file originale va in `config.json.bak`, ma l'utente non lo sa: si ritrova senza
  repository recenti, temi, repository fidati, e nessun messaggio;
- un file che **non è UTF-8** (per esempio salvato da un editor in Latin-1 con un path accentato)
  fa fallire `read_to_string`: si passa a `AppConfig::default()` **senza backup**. Al primo
  salvataggio il file viene sovrascritto e le impostazioni sono perse.

**Riproduzione** (test temporaneo con `CTRLGIT_CONFIG_DIR`): config con un repository recente e
un byte `0xE9` dentro una stringa → `recent_repos` vuoto, nella cartella solo `config.json`.
Config troncato a metà → `recent_repos` vuoto, `config.json.bak` presente.

**Correzione proposta**: leggere i byte e convertirli con `from_utf8_lossy` (si perde solo il
carattere sbagliato); in ogni caso di file illeggibile scrivere il backup prima di tutto. Far
sapere all'interfaccia che le impostazioni sono state ripristinate (un valore restituito da
`load_config`) e mostrare una volta un messaggio con il path del backup.

**Test**: unit test in `config.rs`: un file non UTF-8 mantiene le altre impostazioni; un file
troncato lascia il backup e segnala il ripristino; e2e: il messaggio compare all'avvio.

### 3.4 — Nessun limite alla dimensione di un diff · Medio

**Dove**: `ops.rs:3160` (`change_diff`) e la vista del diff. I limiti esistono per l'editor
(`MAX_EDITABLE_BYTES`, 1 MB), le immagini (64 MB), il diff esadecimale (4 MB), la sintassi
(16 MB), ma non per un diff di testo.

**Cosa succede**: selezionare un file di testo enorme (un log o un dump finito nella cartella di
lavoro) legge tutto il diff in memoria, poi la vista lo divide in righe e lo impagina. In
`ctrlgit-core` da solo, per un file non tracciato da 300 MB: stringa di 318 MB, picco di memoria
da 303 a 913 MB, 0,6 s (in release). La vista aggiunge le sue strutture per riga. Con un file di
qualche GB il sistema può finire la memoria, e un'allocazione fallita chiude il processo (non è
un panic, `run_caught` non lo prende).

**Riproduzione** (test temporaneo): repository con un file `huge.log` non tracciato di 300 MB,
`get_file_diff(..., Unstaged, "huge.log", "?")`, misura di `VmHWM`. La parte dell'interfaccia è
Dedotta.

**Correzione proposta**: un limite (per esempio 50 MB di diff) controllato prima di leggere: la
dimensione del file sul disco per i file della cartella di lavoro, `git cat-file -s` (o gix) per i
blob. Oltre il limite, un messaggio "file too large to show (N MB)" con un bottone *Show anyway* e
*Open in editor*, come fanno VS Code e GitHub Desktop.

**Test**: unit test con un file sparso oltre il limite (risponde subito, senza leggerlo); e2e: il
messaggio compare e *Show anyway* carica il diff.

### 3.5 — Un nome di file non UTF-8 si vede come `caf�.txt` e le azioni sul file falliscono · Basso

**Dove**: `git/exec.rs:350` (l'output di git passa da `from_utf8_lossy`); le azioni sul file
(`ops.rs:2682`, `git_exec_paths` con `:(literal)<path>`).

**Cosa succede**: su Linux un nome di file può non essere UTF-8 (per esempio `caf\xe9.txt`, Latin-1).
CtrlGit lo mostra come `caf�.txt`; Stage, Discard, il diff del file falliscono con `pathspec
':(literal)caf�.txt' did not match any files`. L'errore si vede e non si perde niente; *Stage all*
funziona. Windows e macOS non producono nomi così.

**Riproduzione** (test temporaneo): file `caf\xe9.txt` non tracciato → `parse_status` dà
`caf�.txt`, `stage_files` restituisce l'errore, `git status` lo mostra ancora non tracciato.

**Correzione proposta**: portare i path come byte in tutto il core è un lavoro grande per un caso
raro. Proposta minima: riconoscere i path con `�` che non esistono sul disco e mostrare un
messaggio chiaro ("this file name is not valid UTF-8: rename it, or use Stage All") invece
dell'errore di git.

**Test**: test in `ctrlgit-core` (`cfg(unix)`): lo stage del file dà il messaggio nuovo.

### 3.6 — `parse_status` e `parse_diff_stat` tagliano per byte: panic con output malformato · Basso

**Dove**: `git/parse.rs:162` (`entry[3..]`), `git/parse.rs:463`, `487` e `493` (`status[..1]`).
Simile: `ops.rs:7071` (`rev[..8]` nel nome di ripiego di un patch, solo se `rev` non è ASCII).

**Cosa succede**: le funzioni suppongono che il codice di stato sia ASCII. Con l'output vero di
git è sempre così, quindi non succede; ma un output inatteso (un wrapper di git, un git modificato)
fa andare in panic il refresh, che dopo la fase 2 diventa un errore nella barra di stato.

**Riproduzione**: input casuali, per esempio `parse_diff_stat("\u{feff}abc=2 R. ...")` → panic a
`parse.rs:493`.

**Correzione proposta**: `status.chars().next()` invece di `status[..1]`, `entry.get(3..)` con
`continue` se manca.

**Test**: unit test con i due input che vanno in panic.

### 3.7 — `config.json` di una versione futura: al salvataggio torna alla versione 3 · Basso

**Dove**: `config.rs` (`export_config_to_string` scrive sempre `CONFIG_SCHEMA_VERSION`).

**Cosa succede**: aprire un config scritto da una CtrlGit più nuova funziona bene: le chiavi
sconosciute restano (`unknown_settings`), e un valore di tipo nuovo torna al default con il
backup del file. Però al salvataggio il file dice `ctrlgit.configVersion: 3`. Se la versione più
nuova ha una migrazione che cambia il significato di un valore (come la 3 per `zoomFactor`), al
ritorno la rifarebbe su un valore già migrato (Dedotto: oggi non esiste una versione 4).

**Riproduzione** (test temporaneo): config con versione 99, una chiave sconosciuta e
`ctrlgit.diff.style` di tipo oggetto → dopo `load_config` + `save_config`: versione 3, chiave
sconosciuta presente, `diff.style` al default, `config.json.bak` presente.

**Correzione proposta**: salvare la versione più alta fra quella letta e quella attuale, così una
versione futura non rifà le sue migrazioni.

**Test**: unit test: un config con versione 99 resta 99 dopo il salvataggio.

### 3.8 — `fit::chip` va in panic se un giorno la riga è stretta · Basso

**Dove**: `fit.rs:301`.

**Cosa succede**: `chip_within` restituisce `None` se la riga è larga meno di circa 48 px, e
`chip` fa `expect`. Oggi l'inspector è largo almeno 200 px, quindi non succede; un chiamante
nuovo in un pannello stretto chiuderebbe l'app.

**Correzione proposta**: in `chip`, se non c'è spazio, disegnare solo l'icona con il nome nel
tooltip, senza `expect`.

**Test**: unit test di `chip` in una `Ui` larga 30 px.

### Note

- **Output di git troncato**: un comando fermato (Cancel, timeout) restituisce un errore, non un
  output parziale; `parse_log` scarta i record con meno di 5 campi. Non ho trovato casi in cui un
  output tagliato venga preso per buono.
- **Versione minima di git**: il README chiede Git 2.30+, ma l'app non lo controlla; con un git
  più vecchio gli errori arrivano da git. Da guardare nella fase 7 (piattaforme).
- **Overflow**: il profilo release non controlla gli overflow, ma le sottrazioni su `usize`
  hanno tutte un controllo prima. Gli offset del diff sono `u32` (`diff_view.rs:393`): un diff
  oltre 4 GB sbaglierebbe, ma la memoria finisce prima (3.4).

### Correzioni applicate (fase 3)

Quattro commit, ognuno preceduto da `/verify` (fmt, clippy con `-D warnings`, suite completa:
alla fine 984 superati, 0 falliti, 9 ignorati).

| Punto | Cosa è cambiato | Test |
| :--- | :--- | :--- |
| 3.1 | Quando arriva un diff con un testo diverso per lo stesso file, la selezione e le righe scelte si azzerano (`app.rs`, ricezione dei diff). In più `CodeViewState::fit_to` porta selezione e ambito della ricerca dentro il documento prima di ogni uso (diff e vista file/blame): una riga oltre la fine fa cadere la selezione, un byte a metà carattere torna all'inizio del carattere. | e2e `e2e_a_caret_in_a_diff_that_gets_shorter_on_disk_is_dropped`, `e2e_a_caret_on_a_line_that_changed_on_disk_is_dropped`; `a_selection_left_from_another_text_is_fitted_to_this_one` |
| 3.2 | `fuzzy_match` conta solo caratteri: `basename_idx` è una posizione in caratteri e il testo minuscolo ha un carattere per ogni carattere del testo. La lunghezza che penalizza i path lunghi conta caratteri, non byte. | `paths_in_any_script_match_by_characters` (`日本語/a.rs`, il nome del file dopo una cartella cirillica vince, `İİİİİİİİt`) |
| 3.3 | `load_config_checked` legge i byte: un file non UTF-8 perde solo i caratteri sbagliati e va nel backup così com'era. Ogni file letto non per intero restituisce un `ConfigProblem`; all'avvio la barra di stato dice cosa è tornato al default e dov'è il backup (15 s, come un errore). Un file illeggibile riceve comunque i segreti del portachiavi. | `a_file_not_utf8_costs_only_its_wrong_character_and_is_kept_byte_for_byte`, `a_file_cut_short_is_kept_and_said_to_be_unreadable`, `a_setting_of_the_wrong_type_is_named`, `a_config_file_not_read_in_full_is_said_as_a_failure_with_its_backup` |
| 3.4 | `ops::change_diff_size` stima il diff senza leggerlo (dimensione sul disco per la cartella di lavoro, header dei due blob in process per i commit; nessun limite per i binari). Oltre `DIFF_SIZE_LIMIT` (50 MB) il lettore risponde `TooLarge` e il pannello mostra la dimensione con **Show Anyway**, che legge il diff di quel file per tutta la sessione. | `the_size_of_a_diff_is_known_before_it_is_read`; e2e `e2e_a_diff_too_large_is_read_only_when_asked` |
| 3.5 | `git_exec_paths` (stage, unstage, discard, mark resolved) riconosce un path con `�` che non esiste sul disco e risponde "'…' has a name that is not valid UTF-8 … Rename the file, or use Stage All". Un nome che contiene davvero `�` funziona come prima. | `a_file_name_not_in_utf8_gets_a_clear_message_and_stage_all_takes_it` (solo Linux) |
| 3.6 | `parse_status` salta una riga senza un confine di carattere al byte 3; `parse_diff_stat` prende la prima lettera del codice con `chars()`; il nome di ripiego di un patch esportato prende 8 caratteri. | `status_codes_that_are_not_ascii_are_not_cut_inside_a_character` |
| 3.7 | `sanitize` e l'esportazione tengono la versione più alta fra quella letta e quella attuale. | `a_file_of_a_newer_version_keeps_its_version_when_saved` |
| 3.8 | `fit::chip` senza `expect`: senza spazio disegna solo l'icona, con il nome nel tooltip. | `a_chip_in_a_row_too_narrow_for_its_name_shows_its_icon` |

**Restano** (accettati):
- 3.5: i path restano stringhe UTF-8 in tutto il core. Un file con nome non UTF-8 si vede con `�`,
  le azioni sul singolo file danno il messaggio (il diff del file non l'ho provato: con ogni probabilità fallisce come prima); *Stage All* lo prende.
- 3.4: il limite non vale per la tab Compare (ha già il suo budget di memoria,
  `DIFF_MEMORY_BUDGET`, ma legge comunque ogni diff per intero), e per i commit quando le letture in
  process sono spente (la dimensione non si conosce senza un processo git in più). Per un file in
  stage la stima è la dimensione nella cartella di lavoro, quasi sempre la stessa.
- Nessuna correzione è stata provata nella finestra reale: e2e headless e test del core.


---

## Fase 4 — Correttezza del core

Review sul commit `f61471c`; le correzioni sono in fondo alla sezione. Le riproduzioni sono due test
temporanei in `crates/ctrlgit-core/tests/` (uno per lo stato in process contro la CLI, uno per le
azioni), con git 2.56.0, cancellati dopo l'uso.

### Censimento

Ambito: `git diff cf88e2b..HEAD -- crates/ctrlgit-core` (56 file, circa 27.000 righe aggiunte).
`bisect.rs` ed `encoding.rs` non sono cambiati dopo gli audit: restano fuori.

- **Azioni che riscrivono la storia o possono perdere dati**, lette con la checklist della skill
  `git-semantics` (stato in corso, staged e unstaged insieme, HEAD staccato, niente upstream,
  branch già pubblicato, merge nell'intervallo): push e force push (`push`, `push_to`,
  `push_branch_to`, `lease_on_integrated_tip`), checkout con autostash, fast-forward di un altro
  branch, reset, cherry-pick e revert (anche di merge), Undo/Redo, reword, rebase interattivo e
  autosquash, continue/skip/abort delle operazioni, restart dei conflitti, stash (anche di un
  solo file), discard (file, unstaged, tutto), patch di righe e di hunk, worktree (add, copia dei
  file, remove), clone annullato, LFS (prune, lock), `.gitignore`.
- **Letture in process (gix) contro la CLI**: `tests/inproc_vs_cli.rs` confronta già commit,
  diff, stato, log del grafo, refs, stash, conflitti e submodule. Ho aggiunto in un test
  temporaneo 17 stati che lì mancano: `core.fileMode=false`, `info/exclude`, `core.excludesFile`,
  pattern negati, `core.autocrlf`, `eol` in `.gitattributes`, file tracciato e ignorato,
  `status.showUntrackedFiles` (`no`, `normal`, `false`), cartella con soli file ignorati, link a
  una cartella, file diventato cartella, `core.ignoreCase`, `AD`, `MM` tornato uguale a `HEAD`,
  `.gitignore` annidato. Uno solo dà un risultato diverso (4.7).
- **`git/exec.rs`**: classificazione dei "no" di git, ambiente (prompt, lingua, lock opzionali),
  hook saltati nei replay (4.12). **`git/parse.rs`**: stato, refs, worktree (4.8).
- **Cosa è a posto** (letto e, dove serve, provato): il force with lease *con* upstream e
  `push_branch_to` (reflog del branch, lease esplicito); il checkout con autostash (non applica
  uno stash dell'utente se git non ne crea uno, rimette le modifiche se il checkout fallisce);
  Undo/Redo di commit, amend, reset e checkout; il reword di un commit vecchio (`commit-tree` con
  gli stessi alberi, `update-ref` con il valore vecchio); il rebase interattivo (todo, `edit`,
  `exec`, file dei messaggi tenuti finché serve); discard dalla lista Unstaged (`restore
  --worktree`); stash di un solo file (`diff-tree` + `apply --3way`); restart dei conflitti
  (`checkout --conflict=merge`, poi `REUC`); il clone annullato (cancella solo una cartella
  creata da lui o vuota prima); lo stato in process negli stati sopra; la copia di cartelle nei
  worktree non va in loop infinito (il sistema si ferma a 40 link, ma prima copia, 4.10).

| # | Gravità | Stato | Punto |
| :--- | :--- | :--- | :--- |
| 4.1 | Alto | Riprodotto | *Force with lease* di un branch senza upstream cancella dal remoto i commit di un altro |
| 4.2 | Medio | Riprodotto | Il reword dell'ultimo commit ci mette dentro anche quello che è in stage |
| 4.3 | Medio | Riprodotto | Undo dopo Stash, Unstage All o Discard All dice "Undid the reset" e non fa niente, poi blocca l'Undo del commit |
| 4.4 | Medio | Riprodotto | Il revert di più commit con la stessa data li applica in un ordine a caso: conflitti che git non darebbe |
| 4.5 | Medio | Riprodotto | Lo stash dei file selezionati legge i nomi come pattern: `a[1].txt` mette nello stash anche `a1.txt` |
| 4.6 | Medio | Riprodotto | *Ignore file* su `pages/[id].tsx` nasconde `pages/i.tsx` e `pages/d.tsx`, non il file scelto |
| 4.7 | Medio | Riprodotto | Con `status.showUntrackedFiles=no` lo stato in process e quello di git danno elenchi diversi |
| 4.8 | Basso | Riprodotto | Un rename nella cartella di lavoro (` R`, dopo `git add -N`) produce righe senza senso nella lista |
| 4.9 | Basso | Verificato sul codice | Il merge tool esterno riceve le versioni senza i filtri di git (LFS, fine riga) |
| 4.10 | Basso | Riprodotto | La copia dei file in un worktree nuovo segue i link: un link alla cartella sopra copia il repository 40 volte |
| 4.11 | Basso | Verificato sul codice | L'autosquash sceglie il primo commit che inizia con il soggetto, anche se un altro è uguale |
| 4.12 | Basso | Verificato sul codice | "Skip hooks when replaying commits" non vale per un continue con il messaggio scritto nel box |

### 4.1 — *Force with lease* di un branch senza upstream cancella dal remoto i commit di un altro · Alto

**Dove**: `ops.rs:308` (`push`): quando il branch non ha upstream, `force_args` resta il
`--force-with-lease` nudo e il push va con `--set-upstream <remote> <branch>`.

**Cosa succede**: un `--force-with-lease` senza valore confronta il remoto con
`refs/remotes/<remote>/<branch>`, che il fetch in background tiene aggiornato: il controllo passa
sempre. È proprio il caso che il punto 3 di `GIT_SEMANTICS_AUDIT.md` ha chiuso, ma solo per i
branch con upstream. Scenario: creo `feat` in locale senza upstream, un collega ha già pubblicato
un suo `feat` sul remoto, il fetch in background porta `origin/feat`. Push: rifiutato
(non-fast-forward), il dialogo **Push Rejected** offre *Force Push…* con lease, che passa e
**cancella dal remoto il commit del collega** che io non ho mai visto.

**Riproduzione** (test temporaneo): remoto nudo; `other` pubblica `feat` con il commit X; io creo
`feat` senza upstream, faccio un commit, `git fetch`, poi `ops::push(root, Some("forceWithLease"))`
→ `Ok(())` e sul remoto `feat` non è più X.

**Correzione proposta**: senza upstream, calcolare il lease come fa già `push_branch_to`
(`lease_on_integrated_tip` con `refs/remotes/<remote>/<branch>` e `refs/heads/<branch>`). E dove
non c'è un ramo remoto conosciuto, mai un lease nudo: `--force-with-lease=refs/heads/<b>:` (valore
vuoto: il ref non deve esistere sul remoto).

**Test**: lo scenario sopra rifiuta il push e lascia X sul remoto; un branch nuovo che il remoto
non ha va su con il lease.

### 4.2 — Il reword dell'ultimo commit ci mette dentro anche quello che è in stage · Medio

**Dove**: `ops.rs:4500` (`reword_commit`, caso `target == head`): `git commit --amend -F -`.

**Cosa succede**: `commit --amend` fa il commit dell'indice. Se c'è qualcosa in stage, il
"reword" dell'ultimo commit (dialogo **Save Message**) cambia anche i file del commit. La regola
della skill `git-semantics` dice: cambiare un messaggio non cambia mai un albero. Per i commit più
vecchi è già così (`commit-tree` con gli stessi alberi). Non si perde niente, ma i file spariscono
dalla lista Staged e finiscono in un commit che l'utente non voleva toccare.

**Riproduzione**: commit, `staged.txt` in stage, `reword_commit(HEAD, "new message")` → l'albero di
HEAD è cambiato e `git status` è vuoto.

**Correzione proposta**: `git commit --amend --only -F -`: con `--amend` e senza path, `--only`
cambia solo il messaggio e lascia l'indice com'è (documentato in `git commit`).

**Test**: reword di HEAD con un file in stage: albero uguale, file ancora in stage, messaggio
nuovo.

### 4.3 — Undo dopo Stash, Unstage All o Discard All dice "Undid the reset" e non fa niente · Medio

**Dove**: `ops.rs:4378` (`undo`), `ops.rs:4251` (`last_head_action`).

**Cosa succede**: Stash (`git stash` fa un `reset --hard` interno), Unstage All (`git reset`) e
Discard All (`git reset HEAD`) scrivono nel reflog di HEAD `reset: moving to HEAD`, senza
spostarlo. L'Undo legge l'ultima voce, la prende per un reset e fa `reset --keep HEAD@{1}`, cioè
verso lo stesso commit: niente cambia, ma la barra di stato dice **"Undid the reset"**. Dopo
Discard All questo messaggio può far credere che le modifiche siano tornate. Poi l'Undo
successivo risponde "The last action was an undo": il commit fatto prima non si può più annullare
finché HEAD non si muove.

**Riproduzione**: due commit, un file in stage, `unstage_all` → `undo` = `Ok("Undid the reset")`,
HEAD uguale, file ancora non in stage; secondo `undo` → errore. Uguale dopo `stash_push` e dopo
`discard_all`.

**Correzione proposta**: per Undo e Redo una voce `reset: moving to HEAD` che non ha spostato HEAD
(stesso commit della voce prima) non è un'azione da annullare: si salta e si guarda quella prima,
con `HEAD@{n}` al posto di `HEAD@{1}`. Così dopo uno Stash l'Undo annulla il commit, come se lo
stash non ci fosse, e il messaggio dice cosa ha fatto.

**Test**: dopo Unstage All, Stash e Discard All l'Undo annulla l'ultimo commit (modifiche in
stage) e il Redo lo rimette; un reset vero si annulla come prima.

### 4.4 — Il revert di più commit con la stessa data li applica in un ordine a caso · Medio

**Dove**: `ops.rs:1108` (`replay_commits`, `rev-list --no-walk=sorted`); la selezione arriva da un
`HashSet` (`graph/canvas.rs:2920`), quindi in un ordine qualsiasi.

**Cosa succede**: `--no-walk=sorted` ordina per data del committer. Un rebase, un `commit --amend`
fatto in serie o uno script danno spesso la stessa data (al secondo) a più commit; allora l'ordine
resta quello della selezione, cioè a caso. *Revert N commits* li annulla in un ordine sbagliato e
si ferma con un conflitto che `git revert` dei commit dal più nuovo non darebbe. Lo stesso per
il cherry-pick di una selezione che contiene un merge (`cherry_pick_with_mainline`). Il
cherry-pick normale passa da `cherry_pick_plan`, che usa già `--topo-order`.

**Riproduzione**: tre commit sullo stesso file con la stessa data; `cherry_pick_multiple` con
`[c2, c1, c3]` → conflitto su `add 4`; con `[c3, c2, c1]` → riesce.

**Correzione proposta**: ordinare in ordine topologico (genitori prima dei figli) con
`rev-list --topo-order` limitato alla parte di storia della selezione, e la data solo per i commit
che il cammino non trova.

**Test**: revert di tre commit con la stessa data in ogni ordine di selezione: riesce sempre e
toglie dal più nuovo; cherry-pick con `-m` nello stesso ordine.

### 4.5 — Lo stash dei file selezionati legge i nomi come pattern · Medio

**Dove**: `ops.rs:1185` (`stash_push_with_options`): i path vanno dopo `--` così come sono.

**Cosa succede**: per git un path è un pattern: `a[1].txt` vale anche per `a1.txt`, `*.rs` per tutti
i file `.rs`. *Stash selected files* su `pages/[id].tsx` mette nello stash anche `pages/i.tsx`. Le
altre azioni sui file usano già `:(literal)` (`literal_pathspecs`), lo stash no. Le modifiche non
si perdono (sono nello stash), ma spariscono file che l'utente non ha scelto.

**Riproduzione**: `a[1].txt` e `a1.txt` modificati, stash del solo `a[1].txt` → `git status` vuoto.

**Correzione proposta**: `literal_pathspecs(paths)` anche qui.

**Test**: lo scenario sopra lascia `a1.txt` modificato e mette nello stash solo `a[1].txt`.

### 4.6 — *Ignore file* su `pages/[id].tsx` nasconde altri file, non il file scelto · Medio

**Dove**: `ops.rs:3920` (`GitignoreOptions::for_path`): `file_pattern = "/" + path`, senza escape;
`ops.rs:3963` (`add_patterns_to_gitignore`) toglie anche gli spazi alla fine.

**Cosa succede**: in `.gitignore` `[`, `*`, `?` e `\` sono caratteri speciali, e gli spazi alla
fine si ignorano. Per un file di Next.js come `pages/[id].tsx` CtrlGit scrive `/pages/[id].tsx`:
il file scelto **resta visibile** e vengono ignorati `pages/i.tsx` e `pages/d.tsx`, senza che nessuno lo veda.
Un file nuovo con quel nome non apparirà mai fra i cambiamenti e non verrà mai committato. Un file
che finisce con uno spazio, o inizia con `#` o `!` dentro una cartella, ha lo stesso problema.

**Riproduzione** (git): `pages/[id].tsx`, `pages/i.tsx`, `pages/d.tsx` non tracciati,
`.gitignore` = `/pages/[id].tsx` → `git status` mostra solo `pages/[id].tsx`. Con
`/pages/\[id\].tsx` mostra gli altri due.

**Correzione proposta**: in `file_pattern` (e nelle cartelle) un `\` davanti a `[ ] * ? \ ! #` e
agli spazi finali; `add_patterns_to_gitignore` non toglie più uno spazio preceduto da `\`.

**Test**: `for_path("pages/[id].tsx")` dà `/pages/\[id\].tsx`, e in un repository vero ignora solo
quel file (`git check-ignore`).

### 4.7 — Con `status.showUntrackedFiles=no` le due strade dello stato danno elenchi diversi · Medio

**Dove**: `repo.rs:1075` (`working_status`), `git/parse.rs:734` (`STATUS_ARGS` con
`--untracked-files=all`), `git/inproc.rs:1419` (`status_porcelain`).

**Cosa succede**: la CLI passa `--untracked-files=all`, che vince sulla configurazione: i file non
tracciati si vedono. In process gix legge `status.showUntrackedFiles=no` e non li mostra, anche se
il codice chiede `UntrackedFiles::Files`. Quale delle due vale dipende da *Settings → In-process
reads* e da quando gix decide di tornare a git (per esempio con un file in `skip-worktree`): la
lista dei cambiamenti cambia da sola. Chi usa `no` lo fa di solito per un albero enorme, dove
`--untracked-files=all` costa molto.

**Riproduzione** (test temporaneo): `status.showUntrackedFiles=no`, un file nuovo → in process
`" M tracked.o"`, git `" M tracked.o", "?? newfile.txt"`. Con `normal` e `false` le due strade
danno lo stesso risultato.

**Correzione proposta**: seguire la configurazione dell'utente, come chiede la skill
`git-semantics`: con `no` (o `false`/`off`/`0`) niente file non tracciati in entrambe le strade
(`--untracked-files=no` per la CLI, `UntrackedFiles::None` detto esplicitamente a gix); con ogni
altro valore tutti i file, come oggi.

**Test**: nel confronto `inproc_vs_cli`, lo stato con `no`, `normal` e `false` è uguale nelle due
strade, e con `no` il file nuovo non c'è.

### 4.8 — Un rename nella cartella di lavoro produce righe senza senso nella lista · Basso

**Dove**: `git/parse.rs:142` (`parse_status`): il path vecchio dopo il `\0` viene letto solo
quando la **prima** colonna è `R` o `C`.

**Cosa succede**: dopo `git add -N` (intent-to-add, usato da `git add -p` e da altri strumenti) git
2.56 riconosce un rename anche fra indice e cartella di lavoro e scrive ` R new\0old\0`. Il path
`old` viene letto come una riga di stato: nella lista compaiono un file in stage `txt` con stato
`a` e uno non in stage `txt` con stato `.`, e la cancellazione di `old` non si vede. Le azioni su
quelle righe falliscono. Lo stato in process non c'entra: con un intent-to-add torna a git.

**Riproduzione**: `git mv a.txt b.txt; git reset; git add -N b.txt; git status --porcelain=v1 -z
-uall` → ` R b.txt\0a.txt\0`.

**Correzione proposta**: leggere il path vecchio quando una delle due colonne è `R` o `C`.

**Test**: unit test di `parse_status` con ` R b.txt\0a.txt\0`: una riga non in stage `b.txt` con il
path vecchio, nessuna riga `txt`.

### 4.9 — Il merge tool esterno riceve le versioni senza i filtri di git · Basso

**Dove**: `mergetool.rs:261` (`prepare_merge_files`): `git cat-file blob <id>`, lanciato con un
`Command` suo; `mergetool.rs:400`: `read_to_string(...).unwrap_or_default()`.

**Cosa succede**: `git mergetool` scrive BASE, LOCAL e REMOTE con `git checkout-index --temp
--stage=N`, che applica smudge, `eol` e `core.autocrlf`, come la regola "Keeping the base" della
skill. CtrlGit scrive il blob crudo: per un file LFS il tool mostra il **puntatore** al posto del
contenuto; con `core.autocrlf=true` le tre versioni hanno LF e il file da scrivere ha CRLF, e
molti tool segnano ogni riga come cambiata. In più il comando non passa da `git_exec` (niente
trace nella Git Console, messaggi non in inglese). Dopo il tool, un file non UTF-8 viene letto
come vuoto: "nessun marker rimasto" anche se ci sono.

**Correzione proposta**: le tre versioni con `git checkout-index --temp --stage=N -- <path>`
attraverso `git_exec` (la cartella privata resta, il file viene spostato lì con il nome di
adesso); la lettura dopo il tool con `from_utf8_lossy`.

**Test**: conflitto in un repository con `* text eol=crlf`: le tre versioni hanno CRLF come il
file nella cartella di lavoro; un file Latin-1 con marker dopo il tool dà `markers_remain`.

### 4.10 — La copia dei file in un worktree nuovo segue i link · Basso

**Dove**: `ops.rs:4785` (`worktree_bring_files`, `copy_all`): `is_dir()` e `fs::copy` seguono i
link simbolici.

**Cosa succede**: una cartella in *Copy files* (`ctrlgit.worktrees.copyFiles`) con dentro un link
alla cartella sopra viene copiata dentro sé stessa finché il sistema non si ferma (40 link, "Too
many levels of symbolic links"): prima dell'errore il repository è stato copiato più volte nel
worktree nuovo, `.git` compreso. Un link a un file fuori diventa una copia del file.

**Riproduzione** (test temporaneo): `cfg/a.txt` e `cfg/up -> ..`, copia di `cfg` → `Err("could not
bring cfg: Too many levels of symbolic links")`, dopo aver scritto i livelli intermedi.

**Correzione proposta**: copiare un link come link (`symlink_metadata`, `read_link`), come fa
`cp -R`.

**Test**: la copia di `cfg` dà `cfg/up` come link a `..` e nient'altro.

### 4.11 — L'autosquash sceglie il primo commit che inizia con il soggetto · Basso

**Dove**: `interactive_rebase.rs:428` (`apply_autosquash`): nello stesso giro accetta il soggetto
uguale **o** che inizia con il testo.

**Cosa succede**: git (`todo_list_rearrange_squash`) cerca prima un commit con il soggetto uguale,
poi un hash, poi l'inizio del soggetto. CtrlGit prende il primo commit che va bene in uno dei due
modi: `fixup! Add login` va dopo `Add login page` se questo viene prima di `Add login`. Non
riconosce `fixup! <hash>` né `amend!`. Il piano si vede nell'editor prima di partire.

**Correzione proposta**: tre passate come git: soggetto uguale, hash (prefisso dell'id), inizio
del soggetto; `amend!` come `fixup`.

**Test**: unit test con `Add login page`, `Add login`, `fixup! Add login` → il fixup va dopo
`Add login`; `fixup! <hash corto>` va dopo quel commit.

### 4.12 — "Skip hooks when replaying commits" non vale per un continue con il messaggio · Basso

**Dove**: `git/exec.rs:466` (`git_command`): l'impostazione guarda solo il **primo** argomento;
`ops.rs:1701` e `1712` (`continue_operation_with`) iniziano con `-c commit.cleanup=scissors` o con
`commit`.

**Cosa succede**: con l'impostazione accesa, un rebase continuato con il messaggio scritto nel box
(`-c commit.cleanup=scissors rebase --continue`) e un cherry-pick o revert continuato con il
messaggio (`git commit --no-edit`, poi `--continue`) fanno girare gli hook che l'utente ha chiesto
di saltare. Un hook che legge il nome del branch ferma il rebase di nuovo.

**Correzione proposta**: in `git_command` cercare il comando dopo le coppie `-c <valore>`; in
`continue_operation_with` passare per il commit del passo fermato lo stesso `core.hooksPath` quando
l'impostazione è accesa.

**Test**: con l'impostazione accesa e un `commit-msg` che fallisce sempre, un cherry-pick fermato
da un conflitto si continua con un messaggio scritto.

### Note

- **Il punto 4.1 completa il punto 3 di `GIT_SEMANTICS_AUDIT.md`**, che aveva chiuso il lease
  nudo solo per un branch con upstream. Ora non c'è più nessun `--force-with-lease` senza valore
  nel core.
- **Undo e operazioni che toccano solo i file** (4.3): l'Undo resta quello di prima per commit,
  amend, reset e checkout; uno stash, *Unstage All* o *Discard All* non si annullano (le
  modifiche scartate non tornano), ma non fermano più l'Undo del commit fatto prima.
- **Lo stato in process** coincide con `git status` in 17 stati in più di quelli già nel confronto
  `inproc_vs_cli`; da qui viene solo il punto 4.7.

### Correzioni applicate (fase 4)

Otto commit, ognuno preceduto da `/verify` (fmt, clippy con `-D warnings`, suite completa: alla
fine 999 superati, 0 falliti, 9 ignorati).

| Punto | Cosa è cambiato | Test |
| :--- | :--- | :--- |
| 4.1 | `push` senza upstream calcola il lease con `lease_on_integrated_tip` su `refs/remotes/<remote>/<branch>`, come `push_branch_to`. Senza un ramo remoto conosciuto `lease_on_integrated_tip` dà `--force-with-lease=<ref>:` (il ref non deve esistere sul remoto), mai il lease nudo. | `force_with_lease_protects_a_branch_without_an_upstream` (rifiuta dopo il fetch, rifiuta senza fetch, un branch nuovo va su con l'upstream) |
| 4.2 | Il reword di HEAD usa `git commit --amend --only`. | `reword_of_the_last_commit_changes_only_its_message` (albero uguale, file in stage e modifica non in stage restano) |
| 4.3 | `last_head_action` legge le ultime 50 voci del reflog di HEAD e salta i `reset: moving to HEAD` che non l'hanno spostato; Undo e Redo tornano a `HEAD@{n+1}` della voce trovata. | `undo_passes_over_a_stash_an_unstage_or_a_discard_that_left_head_where_it_was` (per ognuno dei tre: Undo annulla il commit, Redo lo rimette e lo stato torna uguale) |
| 4.4 | `in_graph_order`: `rev-list --topo-order` dei commit scelti, fermo ai genitori del loro antenato comune (`merge-base --octopus`); la data solo per quelli che il cammino non trova. Usato da revert e cherry-pick con `-m`. | `commits_with_the_same_date_are_reverted_in_the_graph_order_whatever_the_selection` (tre ordini di selezione) |
| 4.5 | `stash_push_with_options` passa i path come `:(literal)`. | `stashing_selected_files_takes_exactly_those_files` |
| 4.6 | `gitignore_escape` e `gitignore_path_pattern` nel core, usati per file, cartella, estensione e più file (anche nei due menu della UI che costruivano il pattern a mano); `add_patterns_to_gitignore` tiene uno spazio finale preceduto da `\`. | `gitignore_patterns_name_one_file_literally`; `ignoring_a_file_ignores_that_file_and_no_other` (con `git ls-files --others --exclude-standard`) |
| 4.7 | `parse::hides_untracked_files` (`no`, `false`, `off`, `0`): in process si dice a gix `UntrackedFiles::None` o `Files`; con git `repo::working_status_with_git` legge l'impostazione e usa `--untracked-files=no` o `all`. | `status_follows_show_untracked_files_in_process_and_with_git` (`no`, `normal`, `all`, `false`: le due strade uguali) |
| 4.8 | `parse_status` legge il path vecchio quando una delle due colonne è `R` o `C`, e lo dà alla colonna che ha il rename. | `a_rename_in_the_working_tree_keeps_its_old_path_out_of_the_list` |
| 4.9 | `prepare_merge_files` scrive ogni versione con `git checkout-index --stage=N --prefix=<cartella privata>/` attraverso `git_exec`, poi la rinomina accanto alle altre; dopo il tool il file si legge con `from_utf8_lossy`. | `the_merge_tool_gets_the_versions_through_the_filters_and_sees_markers_in_any_encoding` (CRLF di `eol=crlf` nelle tre versioni, marker trovati in un file Latin-1) |
| 4.10 | `copy_all` copia un link come link (`read_link`, poi `symlink`; su Windows `symlink_dir` o `symlink_file`). Dove i link non si possono creare (Windows senza modalità sviluppatore) `copy_link_with` copia il file a cui punta un link a un file; un link a una cartella resta un errore, per non ricopiare una cartella dentro sé stessa. | `links_inside_a_copied_folder_are_copied_as_links` (solo Unix); `where_links_cannot_be_made_a_link_to_a_file_is_copied_and_one_to_a_folder_is_not` (il rifiuto di Windows simulato) |
| 4.11 | `apply_autosquash` cerca in tre passate: soggetto uguale, prefisso dell'id, inizio del soggetto. | `autosquash_finds_the_target_as_git_does` |
| 4.12 | `exec::git_subcommand` trova il comando dopo `-c`/`-C` (anche per `GIT_OPTIONAL_LOCKS`); `continue_operation_with` passa `core.hooksPath` vuoto anche quando l'impostazione è accesa. | `the_command_is_found_after_the_options_git_takes_first`; `a_continue_with_a_typed_message_skips_the_hooks_when_the_setting_says_so` (cherry-pick e rebase continuati con hook che falliscono sempre; con l'impostazione spenta l'hook ferma il commit) |

**Restano** (accettati):
- 4.11: `amend!` non è riconosciuto. Per git sostituisce anche il messaggio (`fixup -C`), cosa che
  il piano dell'editor oggi non sa dire; un commit `amend!` resta un *Pick* che si sposta a mano.
- 4.10: su Windows senza modalità sviluppatore un link a un file diventa una copia del file, ma un
  link a una cartella non viene copiato e il messaggio lo dice. Prima veniva copiato il contenuto.
  Un junction non chiede permessi, ma la libreria standard di Rust non sa crearlo.
- 4.7: la strada con git costa un `git config --get` in più a ogni refresh, solo quando le
  letture in process sono spente o tornano a git.
- 4.4: con commit di storie senza antenato comune l'ordine resta quello delle date.
- Provate nella finestra reale (build di debug su Xvfb, repository di prova con un remoto
  locale): 4.1 (*Force with Lease* rifiutato, il commit del collega resta sul remoto), 4.2 (*Save
  Message* con un file in stage: albero uguale, il file resta in stage), 4.3 (*Discard All*, poi
  Undo: "Undid the last commit", Redo lo rimette), 4.5 (*Quick Stash File* su `a[1].txt`: `a1.txt`
  resta modificato), 4.6 (*Add to .gitignore* su `src/[slug].tsx`: sparisce solo quel file). Gli
  altri punti sono coperti solo dai test; nessuna prova su Windows o macOS.

---

## Fase 5 — Layer UI

Review sul commit `665f9ea`; le correzioni sono in fondo alla sezione. Le riproduzioni sono test
e2e temporanei in `crates/ctrlgit-ui/src/app/e2e_tests.rs` (git 2.56.0), cancellati dopo l'uso.

### Censimento

Ambito: `crates/ctrlgit-ui`, soprattutto `app.rs`, `inspector/conflict_merge.rs`, `settings.rs`,
`sidebar/mod.rs`, `inspector/diff_view.rs`, `graph/canvas.rs`, `app/compare_view.rs`. Checklist:
le skill `git-semantics` (scorciatoie, conferme, errori), `write-tests` e `run-app`.

- **Selezioni che arrivano al core**: tutti gli `HashSet` del layer UI. Le selezioni di file
  (`selected_files`, `selected_staged_files`) passano sempre da un filtro sulla lista ordinata dei
  file; le righe del diff (`selected_lines`) servono solo a sapere se una riga è scelta, la patch
  segue l'ordine del diff; i ref nascosti si salvano ordinati. Le selezioni di commit vanno al core
  in ordine qualsiasi, ma il core le ordina: `in_graph_order` (revert, fase 4), `cherry_pick_plan`
  e `branch_rebase_plan` (`--topo-order`), `oldest_first` (Compare). Nessun punto nuovo.
- **Scorciatoie** (109 punti con `key_pressed` o `consume_key`): Ctrl+Z/Y, Ctrl+W/T/Tab, frecce,
  F7, Delete nella barra laterale e tasti dell'editor del rebase guardano già se un campo di testo
  ha la tastiera. Non lo fanno Ctrl+Enter del commit (5.2), Alt+← (5.7) e G/B/S del bisect con un
  dialogo aperto (5.7). Ctrl+F, Ctrl+P, Ctrl+O, Ctrl+B, Ctrl+J, Ctrl+`, F5 e lo zoom scattano anche
  da un campo di testo, ma lì non scrivono niente: vanno bene.
- **ID egui duplicati**: egui li segnala nei build di debug con un testo "🔥 … use of … ID". Un
  test temporaneo li cerca in grafo, Changes (piatto e ad albero, con file in stage e no nella
  stessa cartella), diff, Compare, tutte le pagine di Settings, Reflog, menu di un commit, Git
  Console, palette dei comandi, due commit scelti, uno stash, un merge con conflitti e il merge
  tool. Nessun duplicato. (Lo stesso controllo, provato su due widget con lo stesso ID, li trova.)
- **Stato dopo un refresh o un cambio di repository**: `open_repository_now` e `swap_repo_view`
  (`app/repo_view.rs`) azzerano o salvano per repository quasi tutto (selezioni, diff, editor,
  Compare, reflog, ricerca, messaggi). I risultati dei thread portano il repository da cui
  vengono (`root`) e un'epoca, e quelli di un repository lasciato vengono scartati o detti nella
  barra di stato. Restano fuori l'editor del rebase interattivo (5.1) e l'ancora dello Shift+clic
  nel grafo (5.6).
- **Conferme sulle azioni distruttive**: `DestructiveAction` copre discard, hard reset, stash,
  branch, tag, branch remoti e lock LFS; abort, skip, rimozione di remote e cancellazione di un
  branch non unito hanno il loro dialogo. Mancano *Force Remove Worktree* (5.3), *Restart
  Conflicts* (5.4) e *Reset Defaults* in Settings (5.5).
- **Messaggi d'errore**: la barra di stato mostra la prima riga e il resto nel tooltip, e un
  errore resta 15 secondi con un clic che apre la Git Console. Ma l'errore si riconosce dal
  testo (5.8).

| # | Gravità | Stato | Punto |
| :--- | :--- | :--- | :--- |
| 5.1 | Alto | Riprodotto | *Start Rebase* con un piano preparato prima di un commit nuovo toglie quel commit dal branch, e dice "completed" |
| 5.2 | Medio | Riprodotto | Ctrl+Enter in un dialogo (per esempio *Create Tag*) fa anche il commit del messaggio scritto a metà nel pannello |
| 5.3 | Medio | Verificato sul codice | *Force Remove Worktree* cancella le modifiche non committate e i file nuovi del worktree senza chiedere |
| 5.4 | Medio | Riprodotto | *Restart Conflicts* rimette i marker nei file già risolti a mano, senza chiedere |
| 5.5 | Medio | Verificato sul codice | *Reset Defaults* azzera senza chiedere anche repository recenti, categorie, repository fidati e istruzioni AI per repository |
| 5.6 | Medio | Riprodotto | Dopo un refresh che aggiunge commit lo Shift+clic nel grafo parte dalla riga sbagliata |
| 5.7 | Basso | Riprodotto | Alt+← mentre si scrive chiude il file aperto o porta al repository padre; G/B/S del bisect scattano sotto un dialogo |
| 5.8 | Basso | Verificato sul codice | Alcuni errori si vedono come notizie: 5 secondi, in blu, senza link alla Git Console |

### 5.1 — *Start Rebase* con un piano preparato prima di un commit nuovo toglie quel commit dal branch · Alto

**Dove**: `app.rs:4533` (`start_rebase_editor`), `interactive_rebase.rs:326`
(`run_interactive_rebase`).

**Cosa succede**: l'editor del rebase interattivo prepara il piano (i commit da `base` a HEAD)
quando si apre, e resta aperto finché l'utente non preme *Start Rebase*. Intanto il branch può
cambiare: un commit dal pannello Commit (che resta usabile accanto all'editor), un pull, un
commit da un terminale, un checkout di un altro branch dalla barra laterale. Al via CtrlGit
scrive il piano vecchio come todo di `git rebase -i <base>`: per git un commit che non è nel todo
è un commit da togliere (`rebase.missingCommitsCheck` vale `ignore`). Il commit nuovo sparisce dal
branch (resta solo nel reflog) e la barra di stato dice **"Interactive rebase completed"**. Con un
altro branch in checkout, quel branch viene riscritto con i commit del primo.

**Riproduzione** (e2e temporaneo): *Interactive rebase from here...* su `second`, poi un commit
`late commit` da git e un refresh; *Start Rebase* → `git log` = `second`, `base`.

**Correzione proposta**: prima di scrivere il todo, `run_interactive_rebase` controlla che i commit
di `base..HEAD` (o di tutta la storia, dalla radice) siano esattamente quelli del piano; se no
rifiuta con una frase ("il branch è cambiato, apri di nuovo l'editor"). Per il cherry-pick
interattivo, che va sempre su HEAD, la UI controlla che il branch sia ancora quello scritto
nell'editor (*onto*).

**Test**: core: un commit dopo il piano, e un checkout di un altro branch, fanno rifiutare il
rebase senza toccare nulla. e2e: lo scenario sopra lascia `late commit` e dice perché.

### 5.2 — Ctrl+Enter in un dialogo fa anche il commit del messaggio scritto a metà · Medio

**Dove**: `inspector/mod.rs:1909`: il pannello Commit legge Ctrl+Enter con `key_pressed`, in
qualunque punto della finestra.

**Cosa succede**: il dialogo *Create Tag* crea il tag con Ctrl+Enter, e tutti i dialoghi con un
campo confermano con Enter anche se Ctrl è premuto. Nessuno consuma il tasto: se nel pannello
Commit c'è un messaggio (anche a metà) e qualcosa in stage, lo stesso Ctrl+Enter fa anche il
commit, e il box del messaggio si svuota. Lo stesso vale da qualunque altro campo di testo con il
pannello in vista (filtri, ricerca, editor del rebase). VS Code fa il commit con Ctrl+Enter solo
dal box del messaggio.

**Riproduzione** (e2e temporaneo): file in stage, "half written message" nel Summary, *Create Tag
Here...* su `base`, nome `v1`, Ctrl+Enter → il tag c'è, e c'è anche un commit nuovo.

**Correzione proposta**: Ctrl+Enter fa il commit quando il Summary o la Description hanno la
tastiera, oppure quando nessun campo ce l'ha e nessun dialogo, menu o palette è aperto.

**Test**: e2e: lo scenario sopra crea il tag e nessun commit, il messaggio resta; Ctrl+Enter dal
Summary fa ancora il commit.

### 5.3 — *Force Remove Worktree* cancella le modifiche del worktree senza chiedere · Medio

**Dove**: `sidebar/mod.rs:3287`, `app.rs:7340` (`SidebarAction::RemoveWorktree`).

**Cosa succede**: `git worktree remove --force` cancella la cartella del worktree anche con
modifiche non committate e file non tracciati. Il pulsante sta subito sotto *Remove Worktree*, e
spesso si preme proprio dopo che quello è stato rifiutato perché il worktree "contains modified
or untracked files". Nessuna conferma: tutto il lavoro non committato di quel worktree è perso.
*Discard All*, che fa lo stesso nella cartella aperta, chiede sempre.

**Correzione proposta**: una `DestructiveAction::ForceRemoveWorktree` con la frase "le modifiche
non committate e i file nuovi in <cartella> saranno cancellati", sempre chiesta come le altre
azioni senza un'impostazione.

**Test**: e2e: *Force Remove Worktree* su un worktree con una modifica chiede; Cancel lascia il
worktree e la modifica, la conferma lo toglie.

### 5.4 — *Restart Conflicts* butta le risoluzioni fatte a mano senza chiedere · Medio

**Dove**: `app.rs:3389` (pulsante del banner), `inspector/operation_panel.rs:398` e `:422` (tutti e
per file), `app.rs:3836` (`restart_conflicts`).

**Cosa succede**: `restart_conflict_resolution` fa `git checkout --conflict=merge` dei file in
conflitto e di quelli già segnati come risolti (attraverso `REUC`): il contenuto scritto a mano
viene sostituito dai marker. È giusto che si possa fare, ma il pulsante del banner sta accanto ad
*Abort*, che chiede conferma, e questo no. Una risoluzione lunga si perde con un clic (il blob
risolto resta solo come oggetto non raggiungibile).

**Riproduzione**: il test esistente
`e2e_conflict_resolution_auto_opens_hides_sidebar_counts_commits_and_restarts` risolve un file, fa
clic su *Restart Conflicts* e i marker tornano subito, senza dialogo.

**Correzione proposta**: un dialogo che nomina i file (o "tutti i conflitti di questo commit") e
dice che le risoluzioni scritte andranno perse.

**Test**: e2e: *Restart conflicts* su un file risolto chiede; Cancel lascia la risoluzione, la
conferma rimette i marker.

### 5.5 — *Reset Defaults* azzera senza chiedere anche repository, categorie e repository fidati · Medio

**Dove**: `settings.rs:583` (*Reset Defaults*), `settings.rs:1629` (*Clear All Recent
Repositories*).

**Cosa succede**: *Reset Defaults* ("Reset all application settings to factory defaults") mette
`CtrlGitConfig::default()` e salva, al primo clic. Oltre alle preferenze perde anche dati che non
sono preferenze: la lista dei repository e le categorie della barra laterale, i repository fidati
(`trusted_repositories`: ognuno chiederà di nuovo), i ref nascosti per repository, le istruzioni
AI per repository, i colori dei temi personalizzati. Non si annulla. *Clear All Recent
Repositories* cancella senza chiedere anche tutte le categorie. In più, al salvataggio
`secrets::save` vede che non ci sono più account delle forge e **cancella i loro token dal
portachiavi di sistema** (trovato durante la correzione).

**Correzione proposta**: una conferma nella pagina (il pulsante diventa "Reset all settings?" con
*Reset* e *Cancel*), e il reset tiene i repository: lista, categorie, fiducia, ref nascosti e
istruzioni AI per repository. *Clear All Recent Repositories* chiede allo stesso modo e lo dice se
toglie anche le categorie.

**Test**: e2e: *Reset Defaults* poi *Cancel* non cambia niente; la conferma rimette le preferenze
e tiene repository, categorie e fiducia.

### 5.6 — Dopo un refresh lo Shift+clic nel grafo parte dalla riga sbagliata · Medio

**Dove**: `graph/canvas.rs:1458` (`last_clicked_index`), `app.rs:11605` (`SelectRange`).

**Cosa succede**: l'inizio dell'intervallo dello Shift+clic è il **numero di riga** dell'ultimo
commit cliccato, non il commit. Un refresh che aggiunge commit in cima (un commit, un pull, il
fetch in background con un branch che avanza), un filtro del grafo o un cambio di repository
spostano le righe, e lo Shift+clic seleziona un intervallo che parte da un altro commit. Il menu
dice quanti commit sono scelti, ma *Revert*, *Cherry-Pick* ed *Edit messages* lavorano su
quell'intervallo.

**Riproduzione** (e2e temporaneo): clic su `base`, un commit nuovo da git e un refresh, Shift+clic
su `second` → è scelto solo `second` (atteso: `second` e `base`).

**Correzione proposta**: tenere l'id del commit cliccato e cercarne la riga al momento dello
Shift+clic; se non c'è più, lo Shift+clic sceglie solo il commit cliccato.

**Test**: e2e: lo scenario sopra sceglie `second` e `base`.

### 5.7 — Alt+← mentre si scrive chiude il file aperto o porta al repository padre · Basso

**Dove**: `app.rs:11459` (`editor_back`), `app.rs:9296` (`return_to_parent_key`),
`bisect_panel.rs:89`.

**Cosa succede**: in un campo di testo egui usa Alt+← per spostarsi di una parola (Option+← su
macOS, dove è il tasto di tutti i giorni). Il diff guarda già se si sta scrivendo
(`app.rs:11402`); l'editor di un file aperto no: Alt+← mentre si modifica il file chiude il file
(le modifiche restano in memoria). In un submodule, Alt+← da qualunque campo (messaggio di commit,
merge tool) apre il repository padre, o il dialogo che chiede se lasciarlo. Le lettere G, B e S
del bisect guardano solo i campi di testo: con un dialogo senza campi aperto (una conferma) segnano
il commit.

**Riproduzione** (e2e temporaneo): `open_file_in_editor("a.txt")`, clic nel testo, Alt+← →
`editor_file_path` è `None`.

**Correzione proposta**: Alt+← torna indietro solo quando nessun campo di testo ha la tastiera;
G/B/S solo senza dialoghi, menu o palette aperti.

**Test**: e2e: Alt+← nell'editor sposta il cursore e il file resta aperto; fuori dal testo lo
chiude ancora.

### 5.8 — Alcuni errori si vedono come notizie · Basso

**Dove**: `app.rs:15352` (`is_failure_status`).

**Cosa succede**: la barra di stato riconosce un errore dal testo ("Could not", "Failed", " failed:"
…). Restano fuori, e si vedono 5 secondi in blu senza il clic che apre la Git Console: l'errore di
git di un push trascinato su un branch remoto (`push_branch_to`, il testo di git così com'è), le
azioni su più ref fatte in parte ("Deleted branches: 1 of 2; not done: …"), "AI generation not
started: …", "Created the worktree at …, but …", "… (repository refresh failed)", "The file's
history stopped short: …", "Image decode error: …", "… is not a Git repository", "Not opened: …".

**Correzione proposta**: per i messaggi costruiti dalla UI, una forma che il riconoscimento
conosce; il push trascinato con "Push of '<branch>' failed: …". Separare del tutto errori e notizie
(`set_error`) toccherebbe circa 300 chiamate: resta per la fase 9.

**Test**: unit test di `is_failure_status` con i messaggi sopra.

### Note

- **Il layer UI regge bene il cambio di repository**: `RepoView` tiene per repository ricerca,
  filtri, messaggio di commit, Compare e reflog; i risultati in ritardo vengono scartati o
  detti con il nome del repository. I due punti di stato vecchio (5.1, 5.6) sono stati che non
  sono legati al repository ma alle righe o al piano letti in un momento preciso.
- **Le conferme mancanti** (5.3, 5.4, 5.5) sono azioni che il codice di `DestructiveAction` non
  conosceva: non c'è un posto unico che elenca le azioni che buttano lavoro. La fase 9 può
  proporlo.

### Correzioni applicate (fase 5)

Sei commit, ognuno preceduto da `/verify` (fmt, clippy con `-D warnings`, suite completa: alla
fine 1006 superati, 0 falliti, 9 ignorati).

| Punto | Cosa è cambiato | Test |
| :--- | :--- | :--- |
| 5.1 | `run_interactive_rebase` controlla, prima di scrivere il todo, che i commit di `base..HEAD` (o di tutta la storia) siano esattamente quelli del piano (`plan_out_of_date`); se no rifiuta e dice quanti commit andrebbero persi. Il cherry-pick interattivo si rifiuta nella UI se il branch in checkout non è quello che l'editor nomina (*onto*). | `a_rebase_plan_made_before_the_branch_changed_is_refused` (commit nuovo, altro branch, piano giusto); `e2e_a_plan_made_before_the_branch_changed_is_not_applied` (rebase e cherry-pick) |
| 5.2 | Ctrl+Enter fa il commit solo se il Summary o la Description avevano la tastiera, oppure se nessun campo ce l'ha e nessun dialogo, menu, palette o Clone è aperto (`InspectorState::message_focused`, `keys_free`). `panel_kit::message_editor` dice se i suoi campi hanno la tastiera. | `e2e_ctrl_enter_in_a_dialog_does_not_commit_the_message_being_written` (tag creato, nessun commit, messaggio intatto; dal Summary fa ancora il commit) |
| 5.3 | `DestructiveAction::ForceRemoveWorktree`, sempre chiesta, con la frase sui file modificati e nuovi. *Remove Worktree* senza force resta diretto: git rifiuta un worktree con modifiche. | `e2e_force_removing_a_worktree_asks_first` (Cancel lascia il file, la conferma toglie il worktree) |
| 5.4 | `PromptModal::RestartConflictsConfirm` per il pulsante del banner e per quelli del pannello (tutti e un file): *Keep resolutions* / *Put markers back*. | `e2e_conflict_resolution_auto_opens_hides_sidebar_counts_commits_and_restarts` (ora passa dal dialogo: Keep non cambia lo stato, la conferma rimette i marker) |
| 5.5 | *Reset Defaults* chiede nella pagina e usa `config::preferences_reset`, che tiene lista dei repository, categorie, ultimo repository, fiducia, ref nascosti, istruzioni AI per repository e account delle forge (quindi i loro token); poi `secrets::fill` rimette la chiave del provider AI predefinito, se salvata. *Clear All Recent Repositories* chiede e nomina le categorie. | `a_reset_to_defaults_keeps_what_belongs_to_the_repositories`; `e2e_settings_three_theme_slots_and_export_import_portability` (Cancel non cambia il tema; la conferma tiene lista, categorie e fiducia) |
| 5.6 | `GraphState::last_clicked_hash` al posto di `last_clicked_index`: la riga si cerca al momento dello Shift+clic; se il commit non c'è più, è scelto solo quello cliccato. | `e2e_shift_click_starts_from_the_commit_clicked_after_new_commits_arrive` |
| 5.7 | Alt+← chiude il file o torna al repository padre solo se nessun campo di testo ha la tastiera; G/B/S del bisect solo senza dialoghi, menu e palette (`render_bisect_view` riceve `keys_free`). | `e2e_alt_left_while_editing_a_file_moves_the_caret_and_keeps_it_open` (il file resta aperto; fuori dal testo Alt+← lo chiude) |
| 5.8 | Il push trascinato su un branch remoto dice "Push of '<branch>' to <remote>/<branch> failed: …"; `is_failure_status` riconosce anche "; not done:", " not started:", " stopped short:", "… failed)", "… is not a Git repository", "Not opened:" e il worktree creato "but …". | `failures_are_told_apart_from_other_status_news` (otto messaggi in più, e due notizie che restano notizie) |

**Restano** (accettati):
- 5.8: l'errore si riconosce ancora dal testo. Una `set_error` separata da `set_status` toccherebbe
  circa 300 chiamate: è una proposta per la fase 9.
- 5.1: dopo il rifiuto il piano modificato non si tiene: l'editor si riapre da capo, sui commit
  di adesso.
- 5.7: le lettere del bisect non hanno un e2e con un dialogo aperto; il caso è verificato sul
  codice.
- Visto nella finestra e fuori dall'ambito: nell'editor del rebase interattivo, a 1280 px di
  larghezza, i pulsanti in basso (*Autosquash*, *Reset*, *Cancel*, *Start Rebase*) coprono la riga
  delle scorciatoie; nella colonna di Settings, in una finestra alta 820 px, *Reset Defaults* è
  tagliato sotto *Import Settings…* finché non si riduce lo zoom. Da riprendere con le prove di
  layout (`e2e_layout_survives_very_long_names`).
- Provate nella finestra reale (build di debug su Xvfb `:99`, repository di prova nello
  scratchpad con un worktree, `XDG_CONFIG_HOME` temporanea): 5.1 (commit fatto da fuori con
  l'editor aperto: *Start Rebase* rifiutato in rosso, il commit resta), 5.2 (Ctrl+Enter in *Create
  Tag* crea il tag, il messaggio "half" resta e nessun commit), 5.3 (dialogo *Force Remove
  Worktree*, Cancel lascia `work.txt`), 5.5 (la domanda appare; la conferma rimette lo zoom a 100%).
  Gli altri punti sono coperti solo dai test; nessuna prova su Windows o macOS.

## Fase 6 — Prestazioni

Review sul commit `c31d02a`; le correzioni sono in fondo alla sezione. Checklist: la skill
`performance` (budget, regole 0–6, benchmark). Misure in release su questo portatile Linux (6
core, git 2.56.0), con i benchmark ignorati della suite e un benchmark temporaneo per le viste che
nessuno misura (barra laterale, scheda Files, palette, console), cancellato dopo l'uso. Il tempo
di ogni pannello è stato preso con stampe temporanee di `Instant::now()` in `ui()` e in
`render_scrolled_diff`, tolte dopo.

### Repository di prova

Costruiti nello scratchpad con `scripts/bench_repos.py` (mai repository reali):

| Repository | Contenuto |
| :--- | :--- |
| `big-history` | 30.001 commit, 35.000 file, 200 branch e 200 tag, 5.000 modifiche, un diff da 100.000 righe (`huge.txt`) |
| `big-compare` | due commit con 5.000 file cambiati |
| `big-conflicts` | 30.000 commit e un merge fermo su 300 conflitti |
| `big-wide` | 30.001 commit, **80.001 file**, **50.001 modifiche**, **9.399 ref** (3.000 branch locali in 50 cartelle, 3.000 tag, 3.000 branch remoti, su commit diversi) |

### Censimento

- **Benchmark esistenti** (`bench_graph`, `bench_workflows`, `bench_compare`) su `big-history` e
  `big-compare`: grafo, Compare e conflitti restano nei numeri della skill (scroll di Compare 0,64
  ms, salto fino al diff 4,5 ms, heap dopo Compare 11,5 MB; scroll fino alla fine della storia 0,58
  s, frame peggiore 6,7 ms). **Il diff da 100.000 righe no**: 11,6 ms per frame invece di 2,3
  (6.1).
- **Processi git**: tutto `bench_workflows` su `big-wide` (apertura, 3 refresh completi, 5 refresh
  periodici, dettagli, diff) avvia **un** processo (`git config --list`, il controllo di fiducia
  all'apertura). Le letture in process coprono refresh, stato, dettagli e diff; il controllo della
  configurazione resta a 7 accessi per richiesta.
- **Regola 1 (niente disco né processi per frame)**: gli accessi al disco del layer UI sono nei
  gestori dei clic o degli eventi (cartelle scelte, sottomoduli, clone), tranne la toolbar e la
  barra di stato (6.6) e lo stato LFS letto da `.gitattributes` al massimo ogni 2 secondi
  (`lfs_local_state_cached`, accettabile). I risultati di `which` sono in cache
  (`is_lfs_installed`, `is_editor_available`).
- **Regola 2 (frame O(visibile))**: grafo, Compare (lista e stream), diff, editor dei conflitti,
  reflog, cronologia del file, diff esadecimale e palette usano `show_rows`/`show_viewport`. Non
  lo fanno la barra laterale dei ref (6.2), le liste dei file cambiati (6.3) e la scheda Files
  (6.4), che passano su tutte le righe a ogni frame. Su `big-wide` il frame inattivo del grafo è
  di **35 ms**: barra laterale 17,6, lista delle modifiche 13,3, grafo 0,6, tassellazione 3,2.
- **Cache**: limiti e proprietari già verificati nella fase 2; nessuna cache nuova da allora. La
  console copia a ogni frame il suo log (al massimo 120 voci da 12 KB): limitato, accettato.
- **Lavoro in background**: il refresh periodico con 50.001 modifiche costa 158 ms, su un thread
  (lineare: 70 ms con 5.000).

| # | Gravità | Stato | Punto |
| :--- | :--- | :--- | :--- |
| 6.1 | Medio | Riprodotto | Diff di 100.000 righe: 11,6 ms per frame invece di 2,3; il controllo "binario o LFS" scorre tutto il diff tre volte a frame |
| 6.2 | Medio | Riprodotto | La barra laterale disegna tutti i ref a ogni frame: 17,6 ms con 9.399 ref |
| 6.3 | Medio | Riprodotto | Le liste dei file cambiati passano su tutte le righe: 13,3 ms ad albero e 7,5 ms piatte con 50.001 file |
| 6.4 | Basso | Riprodotto | Scheda Files con le cartelle aperte: 12,4 ms per frame con 80.001 file |
| 6.5 | Basso | Riprodotto | Palette dei file: `git ls-files` sul thread UI alla prima apertura, la ricerca su tutti i file a ogni tasto |
| 6.6 | Basso | Verificato sul codice | Toolbar e barra di stato guardano il disco a ogni frame quando c'è un editor impostato |

### 6.1 — Diff di 100.000 righe: 11,6 ms per frame invece di 2,3 · Medio

**Dove**: `app.rs:1957` (`is_hex_diff_active`), chiamata da `app.rs:11031` (barra del diff),
`11167` (bottoni *Stage/Discard Binary*) e `11286` (scelta della vista); dentro,
`hex_diff.rs:143` (`is_binary_diff_text`: tre `contains` su tutto il testo) e `hex_diff.rs:153`
(`is_lfs_pointer_diff`: `lines().any(...)` su tutte le righe), aggiunta con il commit `8fe57c1`
(LFS), dopo i numeri della skill.

**Cosa succede**: per decidere se mostrare il diff esadecimale, ogni frame cerca "Binary files",
"GIT binary patch", " differ" e le righe di un puntatore LFS in tutto il testo del diff, fino a
tre volte. Su un diff di 4 MB (100.000 righe) ogni controllo costa 3,4 ms: 10 ms dei 11,6 di un
frame fermo, e la stessa cosa a ogni movimento del mouse. La vista del diff da sola costa 0,6 ms
(1,1 ms scorrendo). Su `big-wide` (con la barra laterale) lo stesso frame è di 18,7 ms.

**Riproduzione**: `bench_workflows` su `big-history`: "huge diff (Unified), idle: median 11.64
ms" e "(SideBySide) 11.62 ms" (la skill dice 2,3 / 2,2 ms); Ctrl+F 22,4 ms a tasto (la skill dice
9). Una stampa temporanea intorno alla chiamata della riga 11031 misura 3,37 ms.

**Correzione proposta**: decidere una volta per diff: tenere il risultato legato al testo
(`Weak<str>` del diff come `DiffLayout::is_for`, più il path e l'override) e ricalcolarlo solo
quando il testo cambia. Il controllo LFS può fermarsi alle prime righe del primo hunk: un
puntatore è di tre righe.

**Test**: unit test che `is_hex_diff_active` su un diff già visto non lo rilegge (contatore o
tempo su un diff da 4 MB); `bench_workflows` di nuovo intorno ai 2–3 ms.

### 6.2 — La barra laterale disegna tutti i ref a ogni frame · Medio

**Dove**: `sidebar/mod.rs:1705` (lo `ScrollArea` dei ref, con `show` e non `show_rows`),
`sidebar/mod.rs:1763` (`branch_tree::build` e `to_lowercase` di ogni nome a ogni frame),
`show_branch_tree` (`sidebar/mod.rs:606`: per ogni cartella i nomi completi di tutti i branch che
contiene, a ogni frame), le righe dei branch remoti (`2180`) e dei tag (`2904`).

**Cosa succede**: ogni frame la barra laterale ricostruisce gli alberi dei branch, disegna ogni
riga di ogni sezione aperta (con area cliccabile, menu contestuale, trascinamento, testo) anche
fuori dalla vista. Il costo cresce con i ref: 0,77 ms con i 400 di `big-history`, **17,6 ms** con
i 9.399 di `big-wide` (sezioni aperte per default: LOCAL e REMOTE), più 3 ms di tassellazione per
22.000 forme. Con un filtro scritto resta 4,7 ms. Repository aziendali con migliaia di branch
remoti e tag non sono rari; ogni movimento del mouse sul grafo paga questo costo.

**Riproduzione**: benchmark temporaneo su `big-wide`: frame inattivo del grafo 35 ms, di cui
barra laterale 17,6 ms (stampe per pannello).

**Correzione proposta**: saltare le righe fuori dalla vista come fanno le liste dei file
(`panel_kit::skip_offscreen_row`) dentro `show_branch_tree` e nelle sezioni piatte; calcolare i
nomi di una cartella solo quando servono (clic sull'occhio) e lo stato "tutti nascosti" solo se
qualcosa è nascosto. La versione completa (righe appiattite e `show_rows`) costa molto di più:
sezioni comprimibili, cartelle, intestazioni con drag and drop.

**Test**: un test che conta le forme disegnate dalla barra laterale con 5.000 branch (poche
decine, non migliaia); il benchmark della barra laterale.

### 6.3 — Le liste dei file cambiati passano su tutte le righe · Medio

**Dove**: `inspector/mod.rs:1185` (lista *Unstaged* ad albero: confronta a ogni frame
`cached_unstaged_files != repo.working.unstaged`, 50.001 path), `1216` (lista piatta: per ogni
riga `selected_files.contains` e `skip_offscreen_row`), le stesse per *Staged* e per i file di un
commit; negli alberi (`inspector/file_tree.rs:539` `render_commit_tree_node`, `:717`
`render_working_tree_node`) le cartelle (`CollapsingState` di egui) si disegnano sempre, anche
fuori dalla vista.

**Cosa succede**: `skip_offscreen_row` evita di disegnare le righe fuori dalla vista ma le visita
tutte (lo dice la skill: "fine for hundreds, not for 50 000"). Con 50.001 modifiche (un
`npm install` senza `.gitignore`, una cartella generata, un rename di massa) la lista costa
**13,3 ms** per frame ad albero (il default) e **7,5 ms** piatta; i file di un commit da 50.000
file 11,2 / 5,4 ms. Con 5.000 file erano 1,3 ms.

**Riproduzione**: `bench_workflows` su `big-wide`: "working changes (tree), idle: median 34.88
ms", "(flat) 29.49 ms", "wide commit (tree) 33.32 ms"; le stampe per pannello attribuiscono
13,2 / 7,5 / 11,2 ms all'inspector.

**Correzione proposta**: per le liste piatte, calcolare dalla clip rect l'intervallo delle righe
visibili e prendere con un solo `allocate_space` lo spazio delle righe prima e dopo (righe di
altezza fissa), con la riga scelta disegnata quando va portata in vista. Per gli alberi, saltare
in blocco una cartella intera fuori dalla vista con l'altezza misurata quando è stata disegnata,
legata a una generazione dell'albero e delle cartelle aperte (che cambia quando cambiano i file o
si apre o chiude una cartella); il confronto della lista a ogni frame diventa un confronto della
generazione dello stato.

**Test**: unit test di `panel_kit` sull'intervallo visibile; un e2e con 20.000 file che conta le
righe disegnate (poche decine) e controlla che lo Shift+clic e le frecce scelgano ancora i file
giusti fuori dalla vista; `bench_workflows` su `big-wide`.

### 6.4 — Scheda Files con le cartelle aperte: 12,4 ms per frame con 80.001 file · Basso

**Dove**: `inspector/file_tree.rs:204` (`render_repo_tree_node_actions`): le cartelle si
disegnano sempre, i file passano da `skip_offscreen_row`.

**Cosa succede**: con le sole cartelle di primo livello aperte (il default) la scheda costa 1,1
ms; con *Expand All* su 80.001 file **12,4 ms** per frame. Basso perché serve aprire tutto, ma è
la stessa causa di 6.3.

**Riproduzione**: benchmark temporaneo su `big-wide`: "files tab idle (all open): median 27.36
ms", di cui 12,4 ms la barra laterale.

**Correzione proposta**: la stessa degli alberi di 6.3 (cartelle intere fuori dalla vista saltate
con l'altezza misurata).

**Test**: lo stesso conteggio di righe disegnate di 6.3, sulla scheda Files.

### 6.5 — Palette dei file: `git ls-files` sul thread UI e ricerca su tutti i file a ogni tasto · Basso

**Dove**: `modals/command_palette.rs:324` (`open` → `get_repo_files`) e `:383`
(`fuzzy_search` su tutti i file quando cambia la query).

**Cosa succede**: la prima apertura di Ctrl+P in un repository avvia `git ls-files` sul thread
dell'interfaccia: 37 ms con 80.001 file qui, molto di più sotto un antivirus. Poi ogni tasto
cerca fra tutti i file e li ordina: ~33 ms a tasto con 80.001 file (frame di 68 ms contro 35).
La lista non si aggiorna più finché non si cambia repository (un file nuovo non si trova).

**Riproduzione**: benchmark temporaneo su `big-wide`: "palette open (UI thread): 36.9ms, 80001
files", "palette typing: median 68.42 ms".

**Correzione proposta**: leggere i file su un thread all'apertura (la palette mostra "Loading
files…" finché non arrivano) e rileggerli a ogni apertura dopo un refresh; la ricerca può restare
per tasto (un frame per tasto, sotto i 100 ms del budget di un clic).

**Test**: e2e che apre la palette e controlla che il frame dell'apertura non avvii processi git
(`git_commands_since`), poi che il file cercato compare.

### 6.6 — Toolbar e barra di stato guardano il disco a ogni frame quando c'è un editor impostato · Basso

**Dove**: `app.rs:3645` (bottone *Editor* della toolbar) e `app.rs:10048` (barra di stato) →
`ops::editor_display_name` (`ops.rs:5783`), che fa `Path::new(command).is_file()`.

**Cosa succede**: con un comando dell'editor impostato in Settings (per esempio `code --wait` o
il path di un eseguibile) ogni frame fa due `stat` sul disco solo per scrivere il nome
dell'editor nel tooltip e nella barra di stato. È la regola 1 della skill, lo stesso tipo di
costo di `is_editor_available` (36 ms per frame prima della cache): qui un `stat` per volta, ma su
Windows ogni apertura passa dall'antivirus, e un path di rete che non risponde blocca il frame.
Con il comando vuoto (il default) non succede.

**Correzione proposta**: tenere il nome in cache per comando (come `is_editor_available`), o
calcolarlo quando cambia l'impostazione.

**Test**: unit test che `editor_display_name` chiamato due volte con lo stesso comando guarda il
disco una volta (contatore della cache).

### Note

- **Un commit con migliaia di ref**: con 9.000 ref sullo stesso commit (non realistico, ma
  capitato preparando `big-wide`) il grafo costa 10 ms a frame per quella riga. Spostati i ref su
  commit diversi, il grafo torna a 0,6 ms. Non è un punto.
- **Settings → core.autocrlf** avvia due `git config` sul thread UI la prima volta che la scheda
  si mostra per un repository (2.8, accettato lì).
- **La ricerca nel grafo** filtra le righe caricate solo quando cambia la query o arrivano
  righe; su 30.001 commit resta dentro un frame per tasto.
- **Avvio**: `big-wide` si apre in 0,63 s fino al grafo; `big-history` in 0,13 s.

### Correzioni applicate (fase 6)

Sei commit, ognuno preceduto da `/verify` (fmt, clippy con `-D warnings`, suite completa: alla
fine 1013 superati, 0 falliti, 9 ignorati). Misure in release su questo portatile, con i
benchmark della suite (`bench_workflows`, `bench_graph`) e il benchmark temporaneo della
review; "prima" è il commit `c31d02a`.

| Punto | Cosa è cambiato | Prima → dopo | Test |
| :--- | :--- | :--- | :--- |
| 6.1 | `CtrlGitApp::diff_text_is_binary`: la risposta "binario o puntatore LFS" si tiene per testo, dietro un `Weak<str>` del diff (lo stesso indirizzo è lo stesso testo), e si lascia quando il diff si chiude. | diff da 100.000 righe, fermo / scorrendo: 11,64 / 12,11 ms → 1,03 / 1,51 ms (unified), 11,62 / 12,25 → 1,09 / 1,58 ms (side by side); Ctrl+F 22,4 → 7,9 ms a tasto | `a_diff_is_checked_for_binary_content_once_per_text` (1.000 domande sullo stesso diff da 3,6 MB in meno di 300 ms; un altro testo è riletto; l'override Hex vince; alla chiusura il testo non resta allocato) |
| 6.2 | `show_branch_tree` e le righe dei tag saltano le righe fuori dalla vista (`skip_offscreen_row`); una cartella conta i suoi branch (`branch_count`) e fa i nomi solo al clic sull'occhio; `branch_tree::build` guarda prima l'ultima cartella (git dà i nomi in ordine), non cerca fra tutti i fratelli. | barra laterale con 9.399 ref: 17,6 → 1,8 ms; con un filtro 4,7 → 1,1 ms; tassellazione del frame 3,2 → 0,55 ms (22.148 → 3.489 forme) | `thousands_of_refs_draw_only_the_rows_in_view` (5.000 branch e 5.000 tag: meno di 600 forme; fallisce senza la correzione) |
| 6.3 | `panel_kit::rows_in_view`: le righe in vista si disegnano, le altre prendono il loro posto in due passi, con il passo che le righe disegnate fanno davvero (misurato e tenuto per lista); la riga da portare in vista si disegna dov'è. Liste piatte delle modifiche, dei conflitti, dei file di un commit e del confronto fra commit. Negli alberi `file_tree::FolderHeights`: una cartella tutta fuori dalla vista si salta con l'altezza misurata quando è stata disegnata (per id di cartella, nuovo a ogni albero ricostruito, e per stato delle cartelle aperte; tutto disegnato mentre le cartelle si animano). La selezione dei menu contestuali e i path di *Stage/Unstage All* si fanno quando servono, non a ogni riga e a ogni frame. | modifiche ad albero / piatte (50.001 file): 13,2 / 7,5 → 0,85 / 0,13 ms; un commit da 50.000 file: 11,2 / 5,4 → 1,1 / 0,9 ms; frame fermo del grafo su `big-wide`: 35 → 3,45 ms | e2e `e2e_thousands_of_changed_files_draw_only_the_rows_in_view` (3.000 file, piatto e albero, modifiche e commit: poche decine di righe, meno di 10 cartelle su 30, il file raggiunto con le frecce entra in vista); `a_long_list_draws_the_rows_in_view_where_they_belong`; `rows_that_step_less_than_their_height_still_fill_the_view` |
| 6.4 | La scheda Files usa `FolderHeights` con la forma delle cartelle aperte (`expanded_shape`). | 80.001 file, tutte le cartelle aperte: 12,4 → 0,2 ms | lo stesso e2e (scheda Files: meno di 10 cartelle su 30 disegnate) |
| 6.5 | La palette elenca i file su un thread a ogni apertura (prima: sul thread UI e solo la prima volta), cerca nell'elenco precedente intanto e dice "Loading files…" la prima volta. | apertura sul thread UI con 80.001 file: 36,9 ms → 45 µs; un file aggiunto dopo ora si trova | e2e `e2e_the_file_palette_lists_files_on_a_thread_at_every_opening` |
| 6.6 | `editor_display_name` tiene i nomi degli ultimi 8 comandi. | due `stat` per frame con un editor impostato → nessuno | `an_editor_name_is_looked_up_once_per_command` |

**Regola 0** (niente peggiora): gli altri benchmark sono uguali o migliori. `bench_compare` su
`big-compare` identico (scroll 0,64 ms, salto 4,49 ms, heap dopo Compare 11,5 MB);
`bench_graph` su `big-history` fermo 2,46 → 0,85 ms, scroll fino alla fine 580 → 508 ms; heap
alla fine di `bench_workflows` 36,6 → 36,2 MB; `bench_conflicts` su `big-conflicts` confrontato
con il commit `c31d02a` compilato a parte: uguale o meglio su ogni riga.

**Trovato durante le prove nella finestra reale e corretto** (commit `285f06f`): la prima
versione di `rows_in_view` supponeva che ogni riga avanzasse della sua altezza più lo spazio;
le righe delle modifiche finiscono con i bottoni *Discard* e *Stage*, allocati dentro la riga, e
avanzano meno (23,5 punti invece di 28 con l'interfaccia al 125%). Dopo uno scroll lungo la lista
si fermava qualche riga prima del fondo. Il vecchio codice aveva la stessa incoerenza (le righe
saltate avanzavano 28, quelle disegnate 23,5), che lì non si vedeva.

**Restano**:
- 6.2: la barra laterale visita ancora tutte le righe delle sezioni aperte, ricostruisce gli
  alberi dei branch e, con un filtro, mette in minuscolo ogni nome a ogni frame: 1,8 ms con 9.399
  ref. La versione completa (righe appiattite, alberi tenuti fra un frame e l'altro) tocca
  sezioni, cartelle e drag and drop: non vale il costo adesso.
- 6.3: ad albero la lista delle modifiche confronta ancora a ogni frame tutta la lista per sapere
  se ricostruire l'albero (0,7 ms con 50.001 file); servirebbe un'epoca dello stato di lavoro
  data dal refresh. I file di un commit da 50.000 costano ancora 0,9 ms in qualche passo O(n) del
  dettaglio non trovato. Per 0,2 secondi dopo l'apertura o la chiusura di una cartella l'albero
  si disegna tutto (13 ms con 50.001 file).
- 6.5: la ricerca della palette resta su tutti i file a ogni tasto: ~33 ms con 80.001 file, un
  frame per tasto.
- **Conflitti** (visto con i benchmark, non introdotto da questa fase: uguale al commit
  `c31d02a`): il conflitto da 20.000 righe costa 3,1 ms fermo (la skill dice 1,3), 11–13 ms
  fermo con tutti i conflitti risolti, *Take all* 28 ms (la skill dice 15). Da guardare in una
  fase successiva.
- Un commit con migliaia di ref sulla stessa riga del grafo costa 10 ms a frame (vedi Note).
- Provate nella finestra reale (build di debug su Xvfb `:99`, `big-wide` nello scratchpad,
  `XDG_CONFIG_HOME` temporanea): la barra laterale con 3.200 branch locali scorre con righe
  contigue e il tooltip giusto; le modifiche ad albero e piatte scorrono fino a decine di migliaia
  di righe senza buchi e il clic su `w07667.txt` apre quel file; la scheda Files con tutte le
  cartelle aperte scorre dentro `src/m15`. Nessuna prova su Windows o macOS.

## Fase 7 — Piattaforme

Review sul commit `d1174b7`; le correzioni sono in fondo alla sezione. Questa macchina è Linux
(git 2.56.0) e non ha il target Windows di Rust (Rust di Arch, senza rustup): il codice sotto
`cfg(windows)` e `cfg(target_os = "macos")` è stato letto, non compilato né eseguito. Le
riproduzioni sono un test temporaneo contro `ctrlgit-core`, cancellato dopo l'uso. Dove il
comportamento dipende da Windows o macOS lo stato è "Verificato sul codice" o "Dedotto", e il
punto dice su che cosa si basa.

### Censimento

- **Blocchi per piattaforma**: 103 punti con `cfg(windows)`, `cfg(unix)`, `target_os` o
  `cfg!(…)` in 24 file (test compresi), quasi tutti in `ops.rs` (terminale, editor, link dei worktree),
  `git/exec.rs` (console nascosta, arresto dei processi), `askpass.rs` (socket o porta locale),
  `mergetool.rs`, `trust.rs`, `gitdir.rs` (stampi dei file su Windows), `ai.rs`.
- **Console nascosta** (`hide_console_window`, `CREATE_NO_WINDOW`): c'è per git, curl, gh, glab,
  le CLI dell'AI, `taskkill` e l'editor avviato da `.cmd`. Mancano il merge tool esterno e il
  `cmd.exe` che apre il terminale (7.4).
- **Path e separatori**: la radice del repository passa da `canonical_path`, che toglie `\\?\`
  quando si può (`simplify_verbatim_path`, con test); i path relativi di git (`a/b.txt`) si
  uniscono con `Path::join`, che su Windows accetta i due separatori. La fiducia confronta i path
  senza maiuscole su Windows e macOS. Restano due nomi di cartella costruiti da testo (7.7, 7.8).
- **CRLF**: già coperto dagli audit precedenti e dai test: editor dei file e dei conflitti
  riscrivono `\r\n`, lo stage di righe conserva `\r` (`patch must preserve CRLF`), i marker si
  riconoscono con `\r\n`. Nessun punto nuovo.
- **Askpass**: su Windows una porta locale con un token; il credential helper è un comando `!`
  con il path tra apici e con `/`, come lo vuole la shell di Git for Windows. Su macOS il socket
  sta in una cartella corta (limite di 104 byte). Nessun punto nuovo.
- **Antivirus**: gli stampi dei file e dei ref letti dall'elenco della cartella su Windows
  (`file_stamps`, `hash_tree`), `which` di git una volta per processo, `is_editor_available` in
  cache: a posto. Un `Cancel` su Windows ferma git con `taskkill /F`, che non lascia a git il
  tempo di togliere `index.lock`: il lock vecchio è già proposto da rimuovere (2.2).
- **Programmi esterni trovati sul PATH**: `git-lfs` (7.1), editor (7.3), merge tool, terminale,
  le CLI. Su macOS il PATH di un'app aperta dal Dock è quello minimo del sistema (7.2).
- **Apertura di file, cartelle e link**: tutto passa da `open::that_detached`. Su Windows la
  crate `open` 5.4 avvia `powershell.exe` per ogni apertura (7.5).
- **Packaging**: `scripts/package.sh`, `scripts/package.ps1`, `packaging/`, job `build` di
  `release.yml`. I pacchetti si installano e si controllano nei smoke test; il README dà per
  macOS un'istruzione che non vale più da macOS 15 (7.6).
- **Versione di git**: rimandata qui dalla fase 3 (7.10).
- **Test solo su Windows/macOS**: le fixture fissano `core.autocrlf false`, i test con hook o
  permessi sono sotto `cfg(unix)`, i test dell'app scrivono la configurazione in un'area
  temporanea anche su Windows (`CTRLGIT_CONFIG_DIR`, perché lì `directories` non legge le
  variabili d'ambiente). Ma vedi le Note: il codice delle fasi 0–6 non è mai passato dalla CI di
  Windows e macOS.

| # | Gravità | Stato | Punto |
| :--- | :--- | :--- | :--- |
| 7.1 | Medio | Verificato sul codice | Windows: con Git for Windows Git LFS risulta "non installato", e le funzioni LFS restano spente |
| 7.2 | Medio | Dedotto | macOS: aperta dal Dock o dal Finder, l'app non trova i programmi di Homebrew (git-lfs, node degli hook) |
| 7.3 | Medio | Riprodotto | Un editor con spazi nel path e degli argomenti, o tra virgolette, non parte |
| 7.4 | Basso | Verificato sul codice | Windows: il merge tool avviato da un `.cmd` apre una console che resta aperta |
| 7.5 | Basso | Verificato sul codice | Windows: aprire una cartella, un file o un link avvia PowerShell ogni volta |
| 7.6 | Basso | Verificato sul codice | README: per macOS 15 e successivi l'istruzione per aprire l'app la prima volta non vale più |
| 7.7 | Basso | Riprodotto | Clone da un path Windows (`C:\work\proj`, `\\server\share\repo`): il nome della cartella è sbagliato |
| 7.8 | Basso | Riprodotto | Worktree di un branch `nul`, `aux.txt` o `fix\|bug`: su Windows la cartella proposta non si può creare |
| 7.9 | Basso | Riprodotto | Fiducia: ogni file della cartella degli hook conta come hook (su Windows sempre) |
| 7.10 | Basso | Verificato sul codice | Il README chiede Git 2.30, ma *Stash staged* vuole 2.35 (Ubuntu 22.04 ha 2.34) |
| 7.11 | Basso | Dedotto | macOS: aperta dal Dock, il terminale integrato parte senza `LANG` (locale C) |

### 7.1 — Windows: con Git for Windows Git LFS risulta "non installato" · Medio

**Dove**: `ops.rs:7680` (`is_lfs_installed`: `which::which("git-lfs")`), usata da
`get_lfs_state` (`ops.rs:7803`), *Settings → Git LFS* (`settings.rs:3109`), la scheda Files
(`sidebar/mod.rs:1644`) e l'auto-prune (`app.rs:2173`).

**Cosa succede**: Git for Windows installa `git-lfs.exe` in `C:\Program Files\Git\mingw64\bin`, e
quella cartella non è nel PATH: nel PATH c'è solo `Git\cmd` (problema noto,
[git-for-windows/git#1503](https://github.com/git-for-windows/git/issues/1503)). `git lfs …`
funziona, perché git aggiunge le sue cartelle al PATH dei suoi comandi, ma CtrlGit cerca
`git-lfs` da solo e non lo trova. Con un'installazione normale di Git for Windows, senza
l'installer a parte di Git LFS: *Settings* dice "git-lfs binary was not found on PATH. Install Git
LFS", lo stato LFS resta vuoto (niente file, niente lock, niente avviso dei file non scaricati),
le icone LFS nella scheda Files e l'auto-prune sono spenti. I test LFS della suite, che si saltano
quando `is_lfs_installed` è falso, su Windows probabilmente non girano.

**Riproduzione**: non qui (Linux). Verificato sul codice e sulla struttura di Git for Windows
descritta nell'issue.

**Correzione proposta**: dopo il PATH, cercare `git-lfs` accanto al git in uso: nella sua
cartella e, per Git for Windows (`<Git>\cmd\git.exe`, `<Git>\bin\git.exe` o
`<Git>\mingw64\bin\git.exe`), in `<Git>\mingw64\bin` e `<Git>\clangarm64\bin`. Solo controlli sul
disco, una volta per processo, nessun processo in più.

**Test**: una funzione pura che riceve il path di git e trova `git-lfs` in una finta
installazione di Git for Windows creata in una cartella temporanea (gira su tutte e tre le
piattaforme, con `EXE_SUFFIX`).

### 7.2 — macOS: aperta dal Dock, l'app non trova i programmi di Homebrew · Medio

**Dove**: `apps/ctrlgit/src/main.rs` (nessuna correzione del PATH all'avvio); `find_git`,
`is_lfs_installed` e i processi figli ereditano il PATH dell'app.

**Cosa succede**: un'app aperta dal Finder, dal Dock o da Spotlight riceve da launchd il PATH
minimo `/usr/bin:/bin:/usr/sbin:/sbin`, non quello della shell. CtrlGit usa il git di Apple
(`/usr/bin/git`, va bene), ma nessun processo trova quello che Homebrew mette in
`/opt/homebrew/bin` (Apple Silicon) o `/usr/local/bin` (Intel): in un repository LFS il checkout e
il pull falliscono, perché il filtro `git-lfs` è obbligatorio (`filter.lfs.required`) e git non
lo trova; gli hook che chiamano `node`, `npx` o `python3` di Homebrew (husky, pre-commit)
falliscono con "command not found" e il commit è rifiutato; *Settings* dice che Git LFS non è
installato. Da un terminale (`open -a` o il binario) tutto funziona, e il problema non si vede.
VS Code, GitHub Desktop e Tower leggono l'ambiente della shell di login per questo motivo.

**Riproduzione**: non qui. Dedotto dal comportamento di launchd e verificato sul codice: nessun
punto aggiunge cartelle al PATH (`find_cli_binary` lo fa solo per gh, glab e le CLI dell'AI).

**Correzione proposta**: all'avvio, su macOS e prima di ogni thread, aggiungere **in coda** al
PATH le cartelle che `path_helper` leggerebbe (`/etc/paths`, `/etc/paths.d/*`) e quelle di
Homebrew, se esistono e mancano. In coda: chi apre l'app da un terminale tiene il suo ordine. La
versione completa (l'ambiente della shell di login dell'utente, con nvm, mise, asdf) costa un
avvio della shell con timeout: resta come limite.

**Test**: unit test della funzione che compone il PATH (cartelle aggiunte una volta sola, in
coda, quelle mancanti sul disco saltate), su tutte le piattaforme.

### 7.3 — Un editor con spazi nel path e degli argomenti non parte · Medio

**Dove**: `ops.rs:5818` (`open_in_editor`), `ops.rs:5705` (`get_editor_detected_path`),
`ops.rs:5802` (`editor_name_of`): il comando si divide con `split_whitespace`, a meno che tutto
il testo sia un file.

**Cosa succede**: *Settings → Editor executable command* accetta "un nome nel PATH o il path
completo". Un path completo da solo funziona, ma con un argomento no: su Windows quasi ogni path
ha uno spazio (`C:\Program Files\Sublime Text\subl.exe -n`), su macOS i path dentro le app
(`/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code --wait`). Il comando
diventa `C:\Program` con argomenti `Files\…`: *Open in Editor* fallisce, Settings dice "not
detected", la toolbar chiama l'editor "Program". Le virgolette, il modo di scriverlo in ogni
shell, restano nel nome del programma. Il merge tool divide lo stesso tipo di comando con
`mergetool::split_command`, che le rispetta.

**Riproduzione** (test temporaneo, su Linux): un editor in `/tmp/…/My Editor/edit`. Il path da
solo lo apre; `…/My Editor/edit -n` → "Failed to launch '/tmp/…/My'", nome "My", non rilevato;
`"…/My Editor/edit" -n` → "Failed to launch '\"/tmp/…/My'".

**Correzione proposta**: una sola funzione che divide il comando: il testo intero se è un file,
altrimenti `split_command` (virgolette singole e doppie, `\` lasciato com'è per i path di
Windows); la usano apertura, rilevamento e nome.

**Test**: unit test della divisione (path con spazi tra virgolette con argomenti, path di
Windows con `\`, nome semplice con argomenti); il test temporaneo sopra come test vero, su Unix.

### 7.4 — Windows: il merge tool avviato da un `.cmd` apre una console che resta aperta · Basso

**Dove**: `mergetool.rs:411` (`run_merge_tool`), `ops.rs:5532` (`open_terminal`, il
`cmd.exe /c start`).

**Cosa succede**: in un'app senza console (le build di release su Windows), un programma da
console avviato senza `CREATE_NO_WINDOW` apre una finestra di console sua. Il merge tool
preimpostato *VS Code* è `code --wait …`, cioè `code.cmd`, che Windows esegue con `cmd.exe`: per
tutto il tempo della risoluzione resta aperta una console nera vuota accanto a VS Code. L'editor
(`open_in_editor`) nasconde già la console dei `.cmd`; il merge tool no. Allo stesso modo il
`cmd.exe /c start cmd.exe` che apre il terminale, quando Windows Terminal non c'è, fa
lampeggiare una console in più prima di quella vera.

**Riproduzione**: non qui. Verificato sul codice.

**Correzione proposta**: una funzione `runs_through_cmd(program)` (estensione `.cmd` o `.bat`,
senza maiuscole) usata da editor e merge tool per nascondere la console; `CREATE_NO_WINDOW` sul
`cmd.exe` esterno del terminale (`start` apre comunque la console nuova).

**Test**: unit test di `runs_through_cmd` (gira ovunque); la console si può vedere solo su
Windows.

### 7.5 — Windows: aprire una cartella, un file o un link avvia PowerShell ogni volta · Basso

**Dove**: tutte le chiamate a `open::that_detached` (*Open Folder* `app.rs:3675`, *Reveal*
`app.rs:5607`, link delle PR e dei token, la cartella del config); la crate `open` 5.4.4
(`windows.rs`): senza la feature `shellexecute-on-windows` prova prima
`powershell.exe -NoProfile -NonInteractive -Command …`, poi `explorer.exe`.

**Cosa succede**: PowerShell ci mette da mezzo secondo a qualche secondo a partire, di più sotto
un antivirus: la cartella o il browser si aprono in ritardo. `that_detached` dice "aperto" appena
PowerShell è partito: se poi PowerShell fallisce (criteri aziendali che lo limitano), non si apre
niente e nessun errore lo dice. La feature `shellexecute-on-windows` usa `ShellExecuteExW`
direttamente.

**Riproduzione**: non qui. Verificato sul codice della crate.

**Correzione proposta**: la feature `shellexecute-on-windows`. Ma per una cartella la crate usa
`SHOpenFolderAndSelectItems`, e dal codice non è chiaro se *Open Folder* aprirebbe la cartella o
la sua cartella madre con la cartella selezionata: va provata su una macchina Windows prima di
cambiarla.

**Test**: solo a mano, su Windows.

### 7.6 — README: per macOS 15 e successivi l'istruzione per aprire l'app non vale più · Basso

**Dove**: `README.md:240`.

**Cosa succede**: il README dice di aprire la prima volta con clic destro → *Apri*. Da macOS 15
Sequoia quel passaggio non scavalca più Gatekeeper per un'app non notarizzata: il sistema dice
che l'app "non è stata aperta" e offre solo *Fine* e *Sposta nel Cestino*. Si apre da
*Impostazioni di Sistema → Privacy e sicurezza → Apri comunque*, dopo un primo tentativo. Chi
segue il README su un Mac recente non riesce ad aprire l'app.

**Riproduzione**: non qui; comportamento documentato da Apple e dalla stampa specializzata dalla
versione 15 (agosto 2024).

**Correzione proposta**: nel README tutte e due le strade: clic destro → *Apri* fino a macOS 14,
*Privacy e sicurezza → Apri comunque* da macOS 15; in alternativa `xattr -dr
com.apple.quarantine /Applications/CtrlGit.app`.

**Test**: nessuno (documentazione).

### 7.7 — Clone da un path Windows: il nome della cartella è sbagliato · Basso

**Dove**: `ops.rs:5934` (`extract_repo_name_from_url`), usata dal dialogo Clone
(`modals/clone_repo.rs:289`).

**Cosa succede**: il nome della cartella si prende dopo l'ultimo `/`, o dopo l'ultimo `:`. Un
repository locale o su una cartella di rete scritto come lo scrive Windows non ha `/`:
`C:\work\proj.git` dà `\work\proj` (dopo il `:` del disco) e `\\server\share\repo.git` dà tutto il
path. Su Windows `parent.join("\work\proj")` è `C:\work\proj`, la radice del disco: con
`C:\work\proj` come sorgente la destinazione proposta è la sorgente stessa. Il dialogo mostra
"Will be cloned to …" e git si rifiuta di clonare in una cartella non vuota: niente si perde, ma il
nome va corretto a mano.

**Riproduzione** (test temporaneo): `C:\work\proj.git` → `\work\proj`; `C:\work\proj` →
`\work\proj`; `\\server\share\repo.git` → `\\server\share\repo`; `C:/work/proj` → `proj`.

**Correzione proposta**: considerare anche `\` come separatore.

**Test**: unit test con i quattro casi.

### 7.8 — Worktree di un branch `nul` o `fix|bug`: su Windows la cartella non si può creare · Basso

**Dove**: `ops.rs:5034` (`worktree_folder_name`), usata da `default_worktree_path`.

**Cosa succede**: git accetta nei nomi dei branch `<`, `>`, `|`, `"` e nomi come `nul`, `con`,
`aux.txt` (verificato con `git check-ref-format --branch`); Windows non accetta quei caratteri nei
nomi dei file, e quei nomi sono dispositivi (`nul` è il nulla, anche con un'estensione). La
cartella proposta per il worktree (`app.worktrees\fix|bug`, `app.worktrees\nul`) non si crea, o
peggio va a finire sul dispositivo. Raro, ma il nome lo sceglie CtrlGit.

**Riproduzione** (test temporaneo): `default_worktree_path("/w/app", "", "fix|bug")` →
`/w/app.worktrees/fix|bug`; `nul` → `/w/app.worktrees/nul`.

**Correzione proposta**: in `worktree_folder_name` sostituire con `-` anche `<>:"|?*`, e
aggiungere `-` ai nomi riservati di Windows. Su tutte le piattaforme: il nome resta leggibile e
la cartella si può aprire anche da Windows (un disco condiviso, WSL).

**Test**: unit test con i nomi sopra.

### 7.9 — Fiducia: ogni file della cartella degli hook conta come hook · Basso

**Dove**: `trust.rs:187` (`hooks_in`), `trust.rs:233` (`is_executable` vale sempre `true` fuori
da Unix).

**Cosa succede**: git esegue solo i file con il nome di un hook (`pre-commit`, `post-checkout`,
…). `hooks_in` conta ogni file che non finisce con `.sample`: un `pre-commit.bak`, un `README`, lo
script di supporto `husky.sh` di husky 4. Su Linux e macOS solo se il file è eseguibile, su Windows
sempre. Il repository viene presentato come uno che "esegue comandi" e chiede fiducia anche quando
git non eseguirebbe niente: un avviso a vuoto insegna a dire sì senza leggere.

**Riproduzione** (test temporaneo, Linux): `husky.sh` e `pre-commit.bak` eseguibili in
`.git/hooks` → `commands_run_by` li elenca tutti e due come hook.

**Correzione proposta**: contare solo i nomi degli hook di git (la lista di githooks(5)).

**Test**: in `tests/repo_trust.rs`, un file con un nome che non è un hook (eseguibile) non è
elencato, `pre-commit` sì.

### 7.10 — Il README chiede Git 2.30, ma *Stash staged* vuole 2.35 · Basso

**Dove**: `README.md:250`; `ops.rs:1253` (`git stash push --staged`, da git 2.35);
`askpass.rs` (`GIT_CONFIG_COUNT`, da git 2.31).

**Cosa succede**: rimandato dalla fase 3. Quasi tutte le letture sono in process (gix), e i
comandi che CtrlGit avvia esistono da prima di 2.30, con due eccezioni: *Stash staged* passa
`--staged`, che git conosce da 2.35 (Ubuntu 22.04 LTS ha 2.34.1: "error: unknown option
`staged'"); il credential helper della sessione passa da `GIT_CONFIG_COUNT`, che git legge da 2.31
(con un git più vecchio la password si chiede di nuovo a ogni comando, senza errori). L'app non
controlla la versione.

**Riproduzione**: non qui (git 2.56). Verificato sul codice e sulle note di rilascio di git.

**Correzione proposta**: README "Git 2.35+"; il rifiuto di `--staged` da un git vecchio diventa
una frase che dice quale versione serve. Un controllo della versione all'avvio costerebbe un
processo in più per poco.

**Test**: unit test della frase costruita dall'errore di git.

### 7.11 — macOS: aperta dal Dock, il terminale integrato parte senza `LANG` · Basso

**Dove**: `terminal.rs:239` (`CommandBuilder::new_default_prog`, con l'ambiente dell'app).

**Cosa succede**: launchd non dà `LANG` alle app; Terminal.app e iTerm lo impostano da soli. La
shell del terminale integrato parte quindi nel locale C: zsh mostra le lettere accentate come
`<0300>` mentre si scrive, `ls` e `git log` mostrano `?` o codici al posto dei caratteri non
ASCII. Da un terminale `LANG` c'è già e non si vede.

**Riproduzione**: non qui. Dedotto dal comportamento di launchd e di zsh.

**Correzione proposta**: con la correzione del PATH (7.2), all'avvio su macOS impostare
`LANG=en_US.UTF-8` quando né `LANG` né `LC_ALL` né `LC_CTYPE` ci sono. A git non cambia niente:
i messaggi restano in inglese (`english_messages`).

**Test**: unit test della funzione che decide (nessuna delle tre → `LANG`; una qualunque → niente).

### Note

- **Il codice delle fasi 0–6 non è mai stato compilato su Windows e macOS.** L'ultima CI completa
  sulle tre piattaforme è quella del tag `v0.14.0` (commit `11e4652`). Da allora 37 commit, circa
  35.000 righe in 102 file Rust, compresi blocchi nuovi sotto `cfg(windows)` (`make_link`,
  `stop_process_tree`) e decine di test nuovi. La CI parte solo con un push su `main` o una pull
  request, e il ramo `code-review-fase-4` non ne fa partire. Letti con cura i blocchi Windows
  nuovi, non ho trovato errori di compilazione, ma solo la CI può dirlo: un *Run workflow* manuale
  su `code-review-fase-4` (test sulle tre piattaforme più i build, senza pubblicare) è il modo più
  economico per saperlo prima della prossima release.
- **Su Windows `ctrlgit --version` non stampa niente in una console**: la build di release è
  un'app grafica (`windows_subsystem = "windows"`) e non ha console. Funziona solo con l'output
  rediretto. Accettato.
- **I smoke test dei pacchetti non avviano il binario**: controllano file, firme e voci di
  registro, non che `ctrlgit --version` parta (una libreria mancante passerebbe). Per la fase 8.
- **Il terminale esterno su macOS è sempre Terminal.app** (`open -a Terminal`), anche per chi usa
  iTerm o Ghostty; su Linux c'è `$TERMINAL`. Una scelta, non un errore.
- ***Reveal in folder* apre la cartella del file senza selezionarlo** (VS Code lo seleziona:
  `explorer /select,`, `open -R`). Una proposta di interfaccia, non di piattaforma.
- `open_in_editor` su Windows ripete l'avvio se l'errore è 26: è `ETXTBSY` di Linux copiato, su
  Windows è un altro errore (`ERROR_NOT_DOS_DISK`). Innocuo. **Tolto il 24/11/2026**: il
  `Text file busy` era dei test, che scrivevano lo script dell'editor nel proprio processo mentre
  un altro thread avviava git; ora lo scrive un `sh` separato (`write_executable` in
  `tests/common` e `src/ops/platform_tests.rs`).

### Correzioni applicate (fase 7)

Sei commit di codice, ognuno preceduto da `/verify` (fmt, clippy con `-D warnings`, suite
completa: alla fine 1024 superati, 0 falliti, 9 ignorati), più uno del README. I test nuovi non
dipendono dalla piattaforma: girano anche nella CI di Windows e macOS, dove controllano proprio il
caso di quella piattaforma (path con `\`, `EXE_SUFFIX`, `;` nel PATH).

| Punto | Cosa è cambiato | Test |
| :--- | :--- | :--- |
| 7.1 | `is_lfs_installed` guarda il PATH e poi `lfs_next_to_git`: `git-lfs` accanto al git in uso, e per Git for Windows in `mingw64\bin` e `clangarm64\bin` dell'installazione (git in `cmd`, `bin` o `mingw64\bin`). Solo controlli sul disco, una volta per processo. *Settings* dice "git-lfs is installed", non più "on system PATH". | `git_lfs_is_found_where_git_for_windows_keeps_it` (finta installazione di Git for Windows, con `EXE_SUFFIX`) |
| 7.2, 7.11 | Modulo nuovo `launch_env`: su macOS `main` chiama `complete_for_an_app_opened_from_the_dock` prima di ogni thread. Aggiunge **in coda** al PATH le cartelle di Homebrew (`/opt/homebrew`, `/usr/local`: `bin`, `sbin`) e quelle di `/etc/paths` e `/etc/paths.d`, se esistono e mancano; imposta `LANG=en_US.UTF-8` se nessun locale è indicato. Da un terminale non cambia niente. | `missing_folders_go_at_the_end_once_and_the_order_already_there_stays`, `shell_folders_are_homebrew_then_path_helper_lists_among_those_that_exist`, `lang_is_set_only_when_no_locale_is_named` |
| 7.3 | `editor_program_and_args`: il testo intero se è un file, altrimenti `mergetool::split_command` (virgolette, `\` lasciato com'è). La usano apertura, rilevamento in Settings e nome nella toolbar. Il suggerimento in Settings dice di mettere tra virgolette un path con spazi. | `an_editor_command_is_split_as_a_shell_would`; `an_editor_with_spaces_in_its_path_and_arguments_starts` (Unix: lo script parte e riceve `--flag`) |
| 7.4 | `git::exec::runs_through_cmd` (`.cmd`, `.bat`); il merge tool nasconde la console di `cmd.exe` come già faceva l'editor. | `shims_that_run_through_cmd_are_told_apart` |
| 7.6 | README: *Privacy e sicurezza → Apri comunque* da macOS 15, clic destro → *Apri* fino a macOS 14, `xattr -dr com.apple.quarantine`. | nessuno (documentazione) |
| 7.7 | `extract_repo_name_from_url` usa anche `\` come separatore. | `a_clone_from_a_windows_path_is_named_after_its_last_folder` |
| 7.8 | `worktree_folder_name` sostituisce anche `<>:"\|?*` con `-` e aggiunge `-` a un nome di dispositivo di Windows (`nul-`, `aux-.txt`, `COM1-`). Su tutte le piattaforme. | `a_worktree_folder_has_a_name_windows_can_make` |
| 7.9 | `hooks_in` conta solo i nomi di githooks(5) (su Windows anche con `.exe`, che Git for Windows prova). | `only_files_named_after_a_hook_count_as_hooks` (`tests/repo_trust.rs`; fallisce senza la correzione) |
| 7.10 | `needs_newer_git`: il rifiuto di `--staged` da un git vecchio dice "Stashing only the staged changes needs Git 2.35 or newer; this is git version …". README: Git 2.35+. | `an_option_an_old_git_does_not_know_says_the_version_needed` |

**Provate nella finestra reale** (build di debug su Xvfb `:99`, repository di prova nello
scratchpad, `XDG_CONFIG_HOME` temporanea): 7.9 (un repository con `husky.sh` e `pre-commit.bak`
eseguibili in `.git/hooks` si apre senza chiedere fiducia); 7.3 (comando `'…/My Editor/edit'
--flag`: la barra di stato lo chiama "edit", il clic lo avvia con `--flag` e il path del
repository); 7.7 (*Clone Repository* con `C:\work\proj.git` propone `proj`); 7.8 (*Add
Worktree* con il branch `fix|nul` propone `demo.worktrees/fix-nul`). Gli altri punti riguardano
solo Windows o macOS: coperti dai test, nessuna prova su quelle macchine.

**Restano**:
- **Da confermare su Windows o macOS** (solo la CI o una macchina vera): 7.1 (che CtrlGit dica
  "git-lfs is installed" con Git for Windows senza l'installer di Git LFS, e che lo stato LFS si
  riempia), 7.2 e 7.11 (aprire CtrlGit.app dal Dock in un repository LFS con git-lfs di Homebrew;
  `echo $LANG` nel terminale integrato), 7.4 (nessuna console accanto a VS Code come merge tool).
  E prima di tutto che il codice compili ancora su Windows e macOS: vedi la prima Nota. Il modo
  più economico è un *Run workflow* manuale di *CI and Release* su `code-review-fase-4`.
- 7.2: la versione minima prende le cartelle di sistema e di Homebrew, non l'ambiente della shell
  di login dell'utente: `node` di nvm, mise o asdf, `~/.local/bin` restano fuori per gli hook.
  Leggerlo vorrebbe dire avviare la shell con un timeout a ogni apertura.
- 7.4: il `cmd.exe /c start cmd.exe` che apre il terminale quando Windows Terminal non c'è fa
  ancora lampeggiare una console. Nasconderla rischia di nascondere anche quella vera, e non si
  può provare qui.
- 7.5: non corretto. La feature `shellexecute-on-windows` della crate `open` toglierebbe PowerShell,
  ma apre le cartelle con `SHOpenFolderAndSelectItems`, e dal codice non è chiaro se *Open Folder*
  aprirebbe la cartella o quella sopra con la cartella selezionata. Da provare su Windows.
- 7.10: l'app continua a non controllare la versione di git; con git 2.30 il credential helper
  della sessione non si installa, senza errori (la password si chiede a ogni comando).
- Le Note restano come sono: `--version` su Windows, smoke test che non avviano il binario (fase
  8), Terminal.app fisso su macOS, *Reveal* che non seleziona il file.

## Verifica su Windows (2026-11-07)

I punti della fase 7 da confermare su Windows, e il codice delle fasi 0–6 compilato ed eseguito
per la prima volta su Windows. Macchina: Windows 11 Pro 26300 (personale, senza l'antivirus
aziendale), Rust 1.99.1 MSVC, Git for Windows 2.52.0 e poi 2.56.0.4 (aggiornato durante la
verifica), Git LFS anche dall'installer a parte, Windows Terminal, VS Code. Le prove sulle
funzioni di `ctrlgit-core` sono programmi usa e getta nello scratchpad, alcuni con
`windows_subsystem = "windows"` come la build di release (senza console, perché è lì che una
console nuova si vede); le finestre di console si contano con `EnumWindows`
(`ConsoleWindowClass`, `CASCADIA_HOSTING_WINDOW_CLASS`). Non ho cliccato nella finestra
dell'app: in questa sessione non c'era il computer use.

### Build, pacchetti e installazione

`scripts/package.ps1` produce `ctrlgit-v0.14.0-windows-x86_64-setup.exe` e lo zip portabile
(Inno Setup 6, cargo-about), ma solo dopo `cargo fetch` (7.14). L'installer, silenzioso e per
utente, aggiorna la 0.14.0 già installata in `%LOCALAPPDATA%\Programs\CtrlGit`: Windows la
registra come "CtrlGit 0.14.0" e l'app si apre. `ctrlgit --version` con l'output rediretto stampa
`ctrlgit 0.14.0` (la Nota della fase 7 sulla console resta com'è).

### Suite e lint su Windows

Primo giro, sul codice com'era: `cargo test --workspace --locked --no-fail-fast` con **6 test
falliti** (7.12, 7.13, 7.16) e clippy con `-D warnings` fermo su `ctrlgit-core` con 3 errori,
dietro i quali ce n'erano altri 5 (7.15). Dopo le correzioni, con Git 2.52: **1005 superati, 0
falliti, 9 ignorati**, clippy pulito; lo stesso con Git 2.56.

### Punti della fase 7

- **7.1, confermato e completato.** Con il PATH di un'installazione normale (sistema più
  `Git\cmd`) il problema non c'è più: Git for Windows recente mette in `Git\cmd` un
  `git-lfs.exe` di 46 KB che rimanda a quello vero, e `which` lo trova. C'è ancora con un git
  preso da `Git\bin`, e con un Git for Windows vecchio. Con solo `Git\bin` nel PATH:
  `lfs_next_to_git` trova `mingw64\bin\git-lfs.exe` (Git 2.52), `is_lfs_installed` è vero e
  `get_lfs_state` conta i file di un repository LFS. **Ma Git for Windows 2.56 ha spostato i
  suoi programmi da `mingw64` a `ucrt64`**: lì la ricerca non trovava niente e Git LFS risultava
  di nuovo non installato. Ora guarda in `ucrt64\bin`, poi `mingw64\bin` e `clangarm64\bin`;
  provato con Git 2.56 (`ucrt64\bin\git-lfs.exe`). Il test usa tutte e due le strutture.
- **7.4, confermato.** Un `.cmd` avviato senza nascondere la console (il controllo) apre una
  finestra di Windows Terminal per tutta la sua durata; il merge tool avviato da
  `run_merge_tool` con un `.cmd` finto che aspetta 5 secondi non ne apre nessuna, e il file è
  risolto. Per il terminale: `cmd.exe /c start cmd.exe` com'era apre e chiude una finestra di
  Windows Terminal prima di quella vera; con `CREATE_NO_WINDOW` sul `cmd.exe` esterno si apre
  solo quella vera. Il dubbio della fase 7 (nasconderla nasconde anche quella vera) non regge:
  corretto in `open_terminal`.
- **7.5, provato, resta rimandato.** Con la feature `shellexecute-on-windows` *Open Folder* apre
  la cartella stessa, non quella sopra con la cartella selezionata (letto da `Shell.Application`:
  stessa `LocationURL`, niente selezionato). La finestra arriva prima: 0,50–0,66 s dalla chiamata
  invece di 1,27–1,56 s con PowerShell (3 prove ciascuno, avvio del programma di prova compreso).
  Ma `that_detached` con ShellExecute **blocca chi chiama per 0,39–0,44 s**, contro i 9 ms di
  adesso: dal thread dell'interfaccia sarebbe un frame fermo per mezzo secondo. La correzione è
  la feature più l'apertura su un thread, in ogni punto che chiama `open::that_detached`.
- **Note.** `open_in_editor` che ripete se l'errore è 26: non provato, resta innocuo.

### 7.12 — Windows: il merge tool non parte · Medio

**Dove**: `mergetool.rs` (`prepare_merge_files`, `git checkout-index --stage=N --prefix=…`).

**Cosa succede**: git crea le cartelle di `--prefix` solo dove trova `/` (`create_directories`
in `entry.c`). Il prefisso è `C:\…\ctrlgit-merge-…\stage-1\`, tutto con `\`: git non crea
`stage-1` e si ferma con "unable to create file …\stage-1\a.txt: No such file or directory".
Ogni *Open in merge tool* su Windows finisce con "Could not read the BASE version", senza avviare
il tool. Non è nella v0.14.0: il passaggio da `checkout-index` è arrivato dopo.

**Riproduzione**: `git checkout-index --stage=1 --prefix=<cartella>\stage-1\ -- a.txt` fallisce;
con `/` o con la cartella già creata funziona. Due test della suite falliscono su Windows per
questo.

**Correzione**: `prepare_merge_files` crea la cartella `stage-N` prima di chiamare git.

**Test**: `the_merge_tool_gets_the_versions_through_the_filters_and_sees_markers_in_any_encoding`
ed `e2e_a_merge_tool_closed_after_switching_resolves_its_own_repository`, che c'erano già e su
Windows ora passano. Provato anche con un `.cmd` vero: riceve i quattro path e risolve il file.

### 7.13 — Windows: *Cancel* aspetta un processo rimasto senza padre · Medio

**Dove**: `git/exec.rs` (`stop_process_tree`, `wait_for_output`, `run_stoppable`).

**Cosa succede**: su Windows lo stop era `taskkill /T /F` sul git avviato. `taskkill /T`
percorre gli id dei padri, e non trova un processo il cui padre è già finito: un `sh` fermato
mentre avviava `sleep`, un hook che lascia un programma in background. Quel processo tiene
aperte le pipe di git, e CtrlGit aspetta la fine delle letture: *Cancel* non ferma niente
finché il processo non finisce da solo (30 s nel test, per sempre con un programma che non
finisce). Su Linux e macOS il gruppo di processi lo prende.

**Riproduzione**: `e2e_cancel_stops_the_git_action_running` fallisce nella suite completa e passa
da solo; con 8 copie in parallelo 1 su 8 fallisce dopo 31 s, e 8 s dopo *Cancel* c'è un
`sleep.exe 30` vivo con il padre morto. Deterministico: l'alias `!(sleep 30 &); sleep 30`.

**Correzione**: su Windows git va in un *job object* appena avviato (`Job::holding`); lo stop
termina il job (tutto quello che git ha avviato, anche senza padre), poi `taskkill /T` per
quello che fosse partito prima di entrare nel job. Senza `KILL_ON_JOB_CLOSE`: chiudere il job
non ferma niente, e un `git gc --auto` lasciato da un comando finito continua. Se Windows rifiuta
il job resta `taskkill`. `windows-sys` 0.61 c'era già nel lock (`notify`, `gix`, `tempfile`):
solo le feature `Win32_System_JobObjects`, `Win32_Security`, `Win32_Foundation`.

**Test**: `a_cancelled_command_stops_what_outlived_its_parent` (tutte le piattaforme): 30,1 s
senza la correzione, 1,2 s con.

### 7.14 — I pacchetti non si costruiscono: `cargo about --frozen` · Medio

**Dove**: `scripts/package.ps1`, `scripts/third_party_licenses.sh`, il passo *Package (Windows)*
di `release.yml` (la correzione 0.2).

**Cosa succede**: `packaging/about.toml` elenca cinque target, e `cargo about generate --frozen`
legge i crate di tutti: su Windows mancano quelli che solo Linux o macOS usano ("failed to
download `ab_glyph` … --frozen was specified"). Una build scarica solo i crate della sua
piattaforma, quindi lo stesso succede nei job della release su un runner nuovo, su tutte e tre le
piattaforme. Nessun tag contiene ancora la 0.2: la prossima release si sarebbe fermata qui.

**Riproduzione**: `package.ps1` su Windows, con il registro di cargo riempito dalla sola build.

**Correzione**: `cargo fetch --locked` prima di `cargo about`, nei tre punti: scarica le versioni
del lock di tutte le piattaforme; `--frozen` resta per `cargo about`.

**Test**: `package.ps1` produce installer e zip con `THIRD_PARTY_LICENSES.txt`. Il job della
release non è stato provato (vedi sotto).

### 7.15 — Clippy fallisce su Windows · Basso

La CI fa il lint solo su Linux. Su Windows, con `-D warnings`: `let mut builder` senza mode in
`ai.rs` e `mergetool.rs` (`unused_mut`), il `return Ok(())` finale di `open_terminal`
(`needless_return`, lo stesso su macOS), e cinque funzioni o import usati solo da test Unix
(`git_status_ok`, `open_in_editor` e `open_terminal` in `ops_workflows_e2e.rs`,
`open_terminal_drawer`, `run_in_terminal`) o solo su Linux (`parse_folder_picker_result`).
Corretti con `cfg` sui test e `cfg_attr(…, allow(…))` con il motivo; `open_terminal` restituisce
il valore del blocco, come già faceva il ramo Linux.

### 7.16 — Due test falliscono su Windows per come sono scritti · Basso

- `option_like_names.rs`: il tag `--output=<path assoluto>` con un path di Windows contiene `:` e
  `\`, che git rifiuta nei nomi dei ref su ogni piattaforma. Ora il marcatore è un nome relativo,
  che git scriverebbe nella cartella in cui gira (il clone), ed è lì che il test controlla.
- `e2e_command_palette_and_quick_file_open`: da 6.5 i file di Ctrl+P arrivano da un thread, e il
  test guardava `a.txt` subito dopo il tasto. Su Linux git risponde entro quei frame, su Windows
  no. Ora aspetta il caricamento, come il test di 6.5.

### Restano

- **macOS** e **la CI sulle tre piattaforme**: niente di questo è stato provato su macOS; il
  job *build* della release (con la correzione 7.14) gira solo in CI.
- **Nella finestra vera su Windows**, a mano: *Cancel* di un fetch, credenziali HTTPS (porta
  locale con token), stage di righe con CRLF, richiesta di fiducia per gli hook, *Open in
  Editor* e merge tool con VS Code.
- 7.5 come sopra.
- Dai benchmark e dai test ignorati (sotto): heap dopo Compare, conflitto risolto a 5,7 ms,
  `status` in process più lento di git, il test del portachiavi che cancella le credenziali vere.
- Nuova nota, tutte le piattaforme: `git_exec_stream` su *Cancel* ferma solo git
  (`child.kill()`), non quello che ha avviato, e non mette git in un gruppo di processi.

Suite con Git 2.56.0.4: clippy pulito, **1005 superati, 0 falliti, 9 ignorati**.

### Test ignorati, su Windows

Otto dei nove, in release dove servono (benchmark sotto):

- `curl_downloads_pictures_and_tells_a_missing_one` (rete) e
  `every_grammar_runs_with_the_pure_rust_regex_engine` (2 s): passano.
- `existing_repository_matches_git` su un clone di questo repository (200 commit): 1480 diff in
  process identici a git, 0 diversi, 0 lasciati a git; 5 s contro 120 s di git. Log di 364
  commit 11 ms contro 67. Unica lettura più lenta di git: **`status` in process 160 ms, git
  137 ms**. Da guardare con la fase 6: lo `status` è quello del tick di refresh.
- **Non eseguito**: `a_credential_saved_in_the_system_keychain_is_not_asked_after_a_restart`.
  Finisce con `forget_credentials`, cioè `CredentialCache::forget_all`, che cancella **tutte**
  le credenziali che CtrlGit ha salvato nel portachiavi del sistema, non solo quella del suo
  host di prova: su questa macchina ci sono quelle vere di github.com (`cmdkey /list`, solo i
  nomi). Il test va riscritto prima di farlo girare su una macchina usata davvero: un nome di
  servizio suo per il portachiavi, o la cancellazione del solo host di prova. Punto per la
  fase 8.

### Benchmark su Windows

Release, repository di `scripts/bench_repos.py` (`compare`, `history`, `conflicts`) e, per
`bench_code_diff`, un clone di questo repository con una modifica a `ops.rs`
(`CTRLGIT_BENCH_BASE=HEAD~15`). Configurazione di git isolata, Git 2.56. Macchina personale:
**senza antivirus aziendale**, che moltiplica ogni avvio di processo e ogni apertura di file.
Confronto con la tabella della skill `performance` (sua macchina Windows 11, "Linux" dove la
tabella lo dice).

| Benchmark | Qui | Tabella |
| :--- | :--- | :--- |
| Grafo, frame fermo | 0,24 ms | 0,2 ms |
| Storia di 30 000 commit fino in fondo / frame peggiore | 0,40 s / 5,6 ms | 0,67 s / 5,4 ms (Linux) |
| Compare 5 000 file: frame di scroll / salto fino al diff | 0,46 / 6,2 ms | 0,5 / 7 ms |
| Compare, scorrendo tutti i file | 0,86 ms | 0,9 ms |
| **Heap dopo aver lasciato Compare** | **11,6 MB** | 5 MB |
| Tick di refresh con 5 000 modifiche / refresh completo | 46,6 / 94,9 ms | 44 / 92 ms |
| Diff di 100k righe, side by side: fermo / scroll | 0,74 / 1,08 ms | 2,2 / 2,9 ms (Linux) |
| Diff di 100k righe, unified: fermo / scroll | 0,67 / 1,01 ms | 1,0 / 1,5 ms (Linux) |
| Ctrl+F nel diff di 100k righe, un tasto (mediana) | 6,9 ms | 9 ms (Linux) |
| Heap alla fine di `bench_workflows` | 36,1 MB | 33 MB (Linux) |
| Aprire un conflitto di 200 righe fino al disegno | 14 ms, 0 processi | 11 ms, 0 |
| Salvare e aprire il conflitto dopo | 102 ms, 1 processo | 82 ms, 1 |
| Conflitto di 20 000 righe: fermo / scroll | 1,5 / 1,75 ms | 1,3 / 1,6 ms |
| Conflitto di 20 000 righe: Take all | 18,3 ms | 15 ms |
| Clic su un file Rust fino al diff, peggiore di 40 | 10,0 ms | 10 ms (Linux, peggiore di 39) |
| Probe della configurazione: refresh completo / tick | 7 / 7 | 7 / 7 |

Quasi tutto è dentro i budget e in linea con la tabella. Da guardare:

- **Heap dopo aver lasciato Compare: 11,6 MB contro 5.** Il benchmark parte da 1,9 MB e mostra
  i primi diff con 11,3 MB: resta quanto serve per i primi diff, come se una parte non venisse
  liberata da `release_compare_memory`. Da capire se è cambiato il codice o il numero di
  riferimento è vecchio.
- **Conflitto di 20 000 righe tutto risolto, frame fermo: 5,7 ms**, sopra i 4 ms del budget (non
  è nella tabella). Con i conflitti aperti è 1,5 ms.
- Un frame da 11,3 ms nello scroll del diff di 100k righe side by side (p90 1,2 ms), uno da
  10 ms nel clic su un file: picchi isolati, come in tabella.
- Conflitti un po' più lenti della tabella (+20–25% su apertura, salvataggio, Take all): senza
  un numero di prima su questa macchina non si può dire se è il codice o la macchina.

## Fase 8 — Test

Review sul commit `3ec7523`, su Windows 11 (la stessa macchina della verifica della fase 7): la CI
è passata alla fase 10. Strumenti: cargo-nextest 0.9.151 (un processo per test, il tempo di
ognuno, più giri per trovare i test instabili), cargo-llvm-cov 0.9.1. Otto giri completi della
suite con nextest (24 test in parallelo), più tre dei soli test di `ctrlgit-ui`.

### Censimento

- **1006 test** (1005 prima di questa fase), 9 ignorati, 4 solo Unix o Linux. Un giro completo
  con nextest: 360–400 s; la somma dei tempi dei singoli test è 6.580 s. 178 test durano più di
  10 s ciascuno sotto quel carico, 438 meno di 1 s.
- **I più lenti**, sotto carico: `pages_give_the_rows_of_a_full_read_in_process_and_with_git`
  393 s (da solo 177 s: è lui la durata della suite), `whole_conflicts_agree_with_git_on_random_merges`
  192 s (da solo 49 s), `conflict_reads_match_git_test` 101 s,
  `ambiguous_edits_align_like_git` 81 s, `a_selected_row_of_a_modification_is_staged_unstaged_or_discarded_in_its_place`
  79 s. Quasi tutti confrontano le letture in process con git, e su Windows ogni processo
  costa 30–40 ms.
- **Instabili** (falliti in un giro, passati negli altri): `e2e_a_branch_created_at_a_commit_takes_the_changes_git_would_refuse_along`
  (8.5) ed `e2e_a_commit_deep_in_the_history_is_brought_into_view` (8.1). Tutti e due passano
  da soli e falliscono solo con la suite completa: su Linux non si erano mai visti.
- **"Leaky"** per nextest (finiti lasciando un processo con le loro pipe aperte), sempre gli
  stessi due: `app_logic_ignores_stale_refreshes_and_handles_async_action_results` e
  `a_diff_is_checked_for_binary_content_once_per_text` (8.7).
- **`app/e2e_tests.rs`**: 18.044 righe, 280 test in un solo file, gli helper sparsi accanto ai
  test che li hanno usati per primi (8.4).
- **Copertura** (Windows, `cargo llvm-cov --workspace`): **85,8% delle righe** (13.350 scoperte
  su 94.145), 86,1% delle funzioni. Fase 0 su Linux: 83,4%. Non del tutto confrontabili: qui il
  codice solo Unix non conta e quello solo Windows sì.

| Copertura | Righe scoperte | File | Fase 0 (Linux) |
| ---: | ---: | :--- | ---: |
| 41,1% | 86 | `ctrlgit-ui/src/dialog.rs` | 22,8% |
| **60,3%** | **620** | `ctrlgit-core/src/forge.rs` | 50,9% |
| 62,9% | 227 | `ctrlgit-ui/src/app/reflog_view.rs` | 64,6% |
| 70,5% | 105 | `ctrlgit-core/src/avatars.rs` | 70,9% |
| 70,7% | 934 | `ctrlgit-ui/src/sidebar/mod.rs` | 68,3% |
| 71,1% | 566 | `ctrlgit-ui/src/inspector/mod.rs` | 66,5% |
| 71,8% | 4.073 | `ctrlgit-ui/src/app.rs` | 69,9% |
| 72,0% | 236 | `ctrlgit-ui/src/terminal.rs` | 74,1% |
| 74,3% | 840 | `ctrlgit-ui/src/graph/canvas.rs` | 75,4% |
| 87,9% | 754 | `ctrlgit-core/src/ops.rs` | 87,7% |

`e2e_tests/bench.rs` (0%) e `apps/ctrlgit/src/main.rs` (19%) sono attesi: benchmark ignorati e
l'avvio della finestra. Nessuna soglia in CI, come deciso nella fase 0.

| # | Gravità | Stato | Punto |
| :--- | :--- | :--- | :--- |
| 8.1 | Medio | Riprodotto | *File History* aperta da un commit vecchio: sotto carico la lista resta in cima invece che sul commit |
| 8.2 | Medio | Riprodotto | Il test del portachiavi di sistema cancella tutte le credenziali vere salvate da CtrlGit |
| 8.3 | Basso | Verificato sul codice | Un test e2e con il nome o il percorso sbagliato passa senza girare |
| 8.4 | Basso | Verificato sul codice | `app/e2e_tests.rs`: 18.044 righe e 280 test in un file |
| 8.5 | Basso | Riprodotto | Un test e2e aspetta il nome del branch ma non la fine del lavoro |
| 8.6 | Basso | Riprodotto | Un test da 177 s su Windows decide la durata della suite |
| 8.7 | Basso | Riprodotto | Due test finiscono lasciando un git in esecuzione |
| 8.8 | Basso | Verificato sul codice | L'allocatore che conta l'heap dei benchmark vale per tutti i test di `ctrlgit-ui` |

### 8.1 — *File History* da un commit vecchio: sotto carico la lista resta in cima · Medio

**Dove**: `inspector/history_view.rs` (`render_file_history`, `FileHistoryState::settle`).

**Cosa succede**: aperta da un commit vecchio, la storia del file seleziona quel commit quando
arriva fra le righe lette e porta la lista lì con un salto (`jump`: un offset impostato a mano
per un frame, perché una riga fuori vista non può farsi vedere da sola). Ma egui può spostare
l'offset dopo che è stato impostato, nello stesso frame: con il *rubber band* lo riporta verso i
limiti del frame prima, quando la lista aveva meno righe, e tanto più quanto più il frame è
durato; un'animazione di scorrimento in corso (`offset_target`, che un offset impostato a mano
non annulla) continua verso la sua riga. Il salto si consumava in quel frame: la lista restava
sulle prime righe, con il commit selezionato fuori vista. Su una macchina lenta o occupata
(frame lunghi, righe lette in più blocchi) chi apre la storia da un commit vecchio non lo vede.

**Riproduzione**: `e2e_a_commit_deep_in_the_history_is_brought_into_view` fallisce in 3 giri
completi su 6 su Windows (sempre dopo circa 70 s), mai da solo (3 su 3) né con 10 copie in
parallelo (20 su 20). Il rubber band è riprodotto in modo deterministico da un test nuovo, con
frame di un secondo (`RawInput::time`): due blocchi di 30 commit, il commit di partenza nel
secondo; fallisce 3 volte su 3 senza la correzione.

**Correzione**: il rubber band spento sulla lista nei frame del salto (come già in diff, blame,
Compare e conflitti: la skill `performance` lo chiede dove si imposta l'offset a mano; 8.11); dopo il frame del salto, se
la riga selezionata non è in vista, il salto si ripete al frame dopo, al massimo 8 volte, così
non combatte mai con lo scorrimento dell'utente. Lo stesso spegnimento del rubber band, solo nei
frame che impostano l'offset, nel grafo (l'area di scorrimento è condivisa dai repository: la
posizione di uno che torna si confrontava con i limiti di quello mostrato prima) e nell'editor
(*Go to line* su un testo riletto più lungo): Dedotto, non riprodotto.

**Test**: `the_commit_opened_from_is_brought_into_view_when_it_comes_in_a_later_batch`
(`history_view.rs`); l'e2e su più giri, sotto.

### 8.2 — Il test del portachiavi cancella le credenziali vere · Medio

**Dove**: `apps/ctrlgit/tests/askpass.rs`
(`a_credential_saved_in_the_system_keychain_is_not_asked_after_a_restart`, `#[ignore]`),
`credential_cache.rs` (`SystemKeychain`, servizio `CtrlGit` fisso).

**Cosa succede**: il test, da lanciare a mano su una macchina con un portachiavi, finisce con
*Forget saved credentials* (`CredentialCache::forget_all`), che cancella **tutte** le credenziali
salvate da CtrlGit nel portachiavi del sistema, non solo quella del suo host di prova. Su una
macchina usata davvero si perdono quelle vere (su questa: github.com).

**Riproduzione**: letto il codice; `cmdkey /list` mostrava `git:https://github.com MatteoDM`,
`git:https://github.com` e la lista `git:saved` sotto il servizio `CtrlGit`. Non eseguito prima
della correzione.

**Correzione**: `credential_cache::use_keychain_service_for_tests` (`#[doc(hidden)]`, una volta
per processo; l'app non la chiama): il test usa il servizio `CtrlGit-test-<pid>`, e alla fine
controlla che non resti niente sotto quel nome. Niente variabili d'ambiente: in Rust 2024
`set_var` non è sicuro con altri thread in giro.

**Test**: eseguito su Windows: passa; le tre voci di `CtrlGit` uguali prima e dopo, nessuna
voce `CtrlGit-test-*` rimasta.

### 8.3 — Un test e2e con il percorso sbagliato passa senza girare · Basso

**Dove**: `app/e2e_tests` (`run_isolated`).

**Cosa succede**: ogni test e2e si riavvia in un processo figlio con `--exact
app::e2e_tests::<nome>`, il nome scritto a mano nel test. Un nome sbagliato (un test rinominato
senza aggiornarlo) o un modulo diverso fa girare 0 test al figlio, che esce con successo: il test
passa senza aver fatto niente. Spostare i test in sottomoduli (8.4) li avrebbe fatti passare
tutti così.

**Correzione**: `run_isolated!` è una macro che passa `module_path!()`, da cui il percorso giusto
del test, ovunque sia; il padre controlla che il figlio abbia eseguito un test ("running 1
test"), altrimenti fallisce dicendo di controllare il nome.

**Test**: i 271 test e2e che girano su Windows passano tutti con il controllo, nei giri sotto.

### 8.4 — `app/e2e_tests.rs`: 18.044 righe e 280 test in un file · Basso

Diviso in `app/e2e_tests/`: `mod.rs` (1.442 righe: `run_isolated!`, `Driver`, fixture, tutti gli
helper, nell'ordine di prima) e un file per argomento, con i test spostati così come erano:
`branches` 40, `diffs` 39, `changes` 32, `conflicts` 25, `graph` 23, `compare` 21, `rewrite`
18, `remotes` 16, `stash` 14, `repos` 13, `settings` 13, `tools` 8, `jobs` 5, `layout` 4,
`bench` 5. L'argomento viene dalle parole del nome del test, con pochi spostamenti a mano. I
test sono gli stessi: 271 su Windows più 4 solo Unix e 5 benchmark ignorati, 280 in tutto.

### 8.5 — Un test aspetta il nome del branch, non la fine del lavoro · Basso

`e2e_a_branch_created_at_a_commit_takes_the_changes_git_would_refuse_along` aspettava che il
branch corrente fosse quello nuovo, poi controllava il messaggio di stato. Il nome si vede appena
un refresh lo legge, mentre il lavoro riapplica ancora lo stash (`git stash pop --index`): sotto
carico il messaggio era ancora "Creating 'feature/carried'…". Ora aspetta anche che nessun
lavoro locale o azione git sia in corso. Gli altri test che aspettano un nome di branch
controllano solo lo stato di git, che a quel punto è già giusto.

### 8.6 — Un test da 177 s su Windows decide la durata della suite · Basso

`pages_give_the_rows_of_a_full_read_in_process_and_with_git` confronta le pagine della storia
con una lettura completa dopo ogni pagina, in tutte le combinazioni (in process e con git, 4
dimensioni di pagina, 7 filtri o ambiti). Con git ogni lettura completa è un refresh intero
(status, ls-files, worktree, stash, remote, config): circa 3.800 processi git. Le letture
complete ripetute (le dimensioni delle pagine arrivano alle stesse somme) ora si ricordano per
repository, modalità, limite, filtro e ambito: il repository non cambia durante il test, quindi
i controlli sono gli stessi. **177 s → 131 s** su Windows. Il resto sono le pagine stesse e i
refresh: una lettura della sola storia richiederebbe un'API nuova di `ctrlgit-core`, non
giustificata da un test; e non si può dividere in due test paralleli perché
`inproc::set_enabled` vale per tutto il processo.

### 8.7 — Due test finiscono lasciando un git in esecuzione · Basso

`app_logic_ignores_stale_refreshes_and_handles_async_action_results` e
`a_diff_is_checked_for_binary_content_once_per_text` finiscono mentre un git avviato dall'app su
un thread lavora ancora, con le pipe aperte: nextest li segna "leaky" in ogni giro. Non cambia i
risultati. Non corretto.

### 8.8 — L'allocatore dei benchmark vale per tutti i test di `ctrlgit-ui` · Basso

`#[global_allocator] CountingAlloc` (in `e2e_tests/mod.rs`) conta l'heap per i benchmark, ma un
allocatore globale vale per tutto il binario di test: ogni allocazione di ogni test di
`ctrlgit-ui` passa da due operazioni atomiche. La skill `performance` lo nota già per la
sintassi (`bench_syntax` è un esempio a parte per questo). Non misurato, non cambiato: spostare
i benchmark in un binario loro è un lavoro per la fase 9.

### Correzioni applicate (fase 8)

| Punto | Cosa è cambiato | Test |
| :--- | :--- | :--- |
| 8.1 | `history_view.rs`: rubber band spento sulla lista nei frame del salto (8.11); il salto si ripete finché la riga è in vista (al massimo 8 frame). `graph/canvas.rs`, `code_editor.rs`: rubber band spento nei frame che impostano l'offset. | `the_commit_opened_from_is_brought_into_view_when_it_comes_in_a_later_batch` (fallisce 3 su 3 senza) |
| 8.2 | `use_keychain_service_for_tests`; il test usa `CtrlGit-test-<pid>` e controlla di non lasciare niente. | eseguito su Windows, credenziali vere intatte |
| 8.3 | `run_isolated!` con `module_path!()`; il padre controlla "running 1 test". | tutti i test e2e |
| 8.4 | `app/e2e_tests/` con `mod.rs` e 15 file per argomento. | tutti i test e2e |
| 8.5 | L'attesa include `local_jobs_pending == 0` e `!git_action_running()`. | il test stesso, nei giri sotto |
| 8.6 | Le letture complete ripetute si ricordano (`full_read_rows`). | il test stesso: 177 → 131 s |

**Giri completi dopo le correzioni** (nextest, Windows): prima di 8.1
`e2e_a_commit_deep_in_the_history_is_brought_into_view` era fallito in 3 giri su 6; dopo, 3 giri
su 3 tutti verdi (1006 superati ciascuno), più 3 giri dei soli test di `ctrlgit-ui` verdi. Una
buona indicazione, non una prova: la causa nell'e2e è uno dei due meccanismi di egui sopra, non
so dire quale. Clippy con `-D warnings` pulito, `cargo fmt` fatto.

**Restano**:
- **Su Linux**, prima di tutto `/verify`: il codice solo Unix e Linux spostato in
  `e2e_tests/` (4 test e i loro helper) qui non è stato compilato.
- 8.7 e 8.8 come sopra; i test lenti dell'elenco (letture in process contro git) restano lenti
  su Windows.
- La copertura: `forge.rs` resta il file del core più scoperto (620 righe), poi `app.rs` in
  assoluto (4.073).

## Verifica su Linux dei commit delle fasi 7–8 (2026-11-08)

I 10 commit da `a0617bc` a `9ab1006` (verifica su Windows della fase 7, fase 8), rivisti su Linux.
`/verify` sul codice com'era arrivato: `cargo fmt --check` e clippy con `-D warnings` puliti,
**1026 superati, 0 falliti, 9 ignorati**: il codice solo Unix e Linux spostato in `e2e_tests/`
compila e passa. Nessuna regressione dei punti delle fasi 1–7. La divisione degli e2e (8.4)
controllata riga per riga: gli stessi 280 test e 367 funzioni, le sole differenze sono quelle
descritte.

- **8.9** — `CHANGELOG.md` (`ucrt64\bin`, `mingw64\bin`) e `docs/DEVELOPMENT.md`
  (`Git\bin\bash.exe`): il `\b` era diventato un backspace (0x08), e su GitHub le note di
  rilascio avrebbero mostrato "ucrt64in". Riscritti; nessun altro carattere di controllo nei
  file di testo del repository.
- **8.10** — Dopo 8.4 restavano riferimenti a `app/e2e_tests.rs`: `README.md`,
  `ARCHITECTURE.md`, le skill `write-tests`, `add-git-operation`, `add-setting`, `git-semantics`,
  `run-app`, `performance`. La skill `write-tests` mostrava ancora `run_isolated(...)` e un
  comando con un percorso di test che non trova più niente
  (`app::e2e_tests::e2e_toolbar_stash_…`, ora `app::e2e_tests::stash::…`). `bench_syntax`
  misurava di default il file sparito ("unreadable"): ora `ops.rs` (8.241 righe).
- **8.11** — In `history_view.rs` il rubber band era spento sempre sulla lista, a differenza
  del grafo e dell'editor: il trackpad non rimbalzava mai ai bordi. Ora solo nei frame del
  salto, compresi quelli ripetuti. `the_commit_opened_from_is_brought_into_view_when_it_comes_in_a_later_batch`
  e `e2e_a_commit_deep_in_the_history_is_brought_into_view` passano.
- **8.12** — Il test del portachiavi (8.2), se si ferma a metà, lasciava le sue voci sotto
  `CtrlGit-test-<pid>`, un nome che nessun giro dopo usa più. Ora una guardia le cancella alla
  fine in ogni caso (`forget_all` sul servizio del test, mai su `CtrlGit`); il controllo finale
  che `forget_credentials` non lasci niente resta prima della guardia. Non eseguito qui: senza
  un portachiavi su questa macchina il test resta ignorato.
- **8.13** — Su Windows lo stop di 7.13 termina tutto il job: anche i processi che git avvia
  per restare vivi, come il demone fsmonitor con `core.fsmonitor=true`, che su Unix escono dal
  gruppo con `setsid`. Succede solo su *Cancel*, e il demone riparte al comando dopo. Dedotto
  dal codice, non provato: da guardare solo se si vede su Windows (Git for Windows potrebbe
  già avviarlo con `CREATE_BREAKAWAY_FROM_JOB`).

## Fase 9 — Manutenibilità

Review sul commit `9ab1006` più le correzioni 8.9–8.12 non ancora committate, su Linux. Nessuna
correzione ancora: i punti aspettano la decisione su cosa correggere. Strumenti: il compilatore
(i moduli di `ctrlgit-ui` resi privati per un momento in `lib.rs`, così `dead_code` vede quello
che nessuno usa; il file è stato rimesso com'era), script che contano gli usi di ogni elemento
`pub` di `ctrlgit-core` fuori dal crate e confrontano i corpi delle funzioni di tutto il
workspace, e la lettura dei due documenti riga per riga contro il codice.

### Censimento

- **138.817 righe** di Rust in tutto. Quattro file da soli ne fanno 36.664, più di un quarto:

| Righe | File | Le parti più grandi |
| ---: | :--- | :--- |
| 16.932 | `ctrlgit-ui/src/app.rs` | `ui()` 3.264 righe, `render_prompt_modal` 2.763, `logic()` 831, `dispatch_sidebar_action` 521; `CtrlGitApp` ha 216 campi, 57 dei quali sono canali |
| 8.241 | `ctrlgit-core/src/ops.rs` | 197 funzioni pubbliche, circa 1.300 righe di test interni |
| 6.433 | `ctrlgit-ui/src/inspector/conflict_merge.rs` | 2.702 righe di test, 1.000 di metodi di `ConflictEditorState` |
| 5.058 | `ctrlgit-ui/src/settings.rs` | 13 funzioni `render_*_section`, da 100 a 550 righe ciascuna |

  Seguono `diff_view.rs` (4.548), `graph/canvas.rs` (4.139), `sidebar/mod.rs` (3.930) e
  `ai.rs` (3.750): grandi, ma ognuno su un solo argomento. Qui non si propone di dividerli.
- **Il modello c'è già**: `app/` ha cinque sottomoduli (`compare_view`, `latest`,
  `reflog_view`, `repo_view`, `repo_work`) con un loro `impl CtrlGitApp`. In Rust un modulo figlio
  vede i campi e le funzioni private del padre, quindi spostare un metodo di `CtrlGitApp` in
  `app/<nome>.rs` non cambia nessuna visibilità. È lo stesso lavoro di 8.4: codice spostato così
  com'era, un commit per passo, controllato con `git diff --color-moved` e `/verify`.

| # | Gravità | Stato | Punto |
| :--- | :--- | :--- | :--- |
| 9.1 | Medio | Verificato sul codice | Settings, identità git: *Apply* ignora gli errori di `git config` e dice sempre "Updated" |
| 9.2 | Basso | Verificato sul codice | `app.rs`: 16.932 righe; `ui()` 3.264 e `render_prompt_modal` 2.763 righe in una funzione |
| 9.3 | Basso | Verificato sul codice | `ops.rs`: 8.241 righe, 197 funzioni pubbliche di 19 argomenti in un file |
| 9.4 | Basso | Verificato sul codice | `conflict_merge.rs`: 6.433 righe, di cui 2.702 di test |
| 9.5 | Basso | Verificato sul codice | `settings.rs`: 5.058 righe, 13 sezioni delle Settings in un file |
| 9.6 | Basso | Riprodotto | Codice morto in `ctrlgit-ui`: 7 varianti di azione mai create, 6 funzioni mai chiamate |
| 9.7 | Basso | Verificato sul codice | API di `ctrlgit-core`: 7 funzioni pubbliche mai usate, circa 160 `pub` usati solo nel crate |
| 9.8 | Basso | Verificato sul codice | Funzioni copiate: `split_remote_branch`, formato dei byte, helper git dei test |
| 9.9 | Basso | Verificato sul codice | 11 commenti di documentazione sopra l'elemento sbagliato |
| 9.10 | Basso | Verificato sul codice | `ARCHITECTURE.md`: albero dei file incompleto, cache di 8 repository (sono 16), patch delle righe superata |
| 9.11 | Basso | Verificato sul codice | `DEVELOPMENT.md`: Rust 1.85 (è 1.95), Git 2.30 (è 2.35), CI "a ogni push" |
| 9.12 | Basso | Verificato sul codice | L'allocatore dei benchmark vale per tutti i test di `ctrlgit-ui` (da 8.8) |

### 9.1 — Settings, identità git: *Apply* ignora gli errori e dice sempre "Updated" · Medio

**Dove**: `settings.rs:2371–2405` (`render_git_identity_section`).

**Cosa succede**: i bottoni *Apply to Current Repository* e *Apply Globally (--global)* lanciano
`git config user.name` e `git config user.email` direttamente dalla funzione che disegna la
pagina, sul thread dell'interfaccia, con `let _ = git_exec(...)`: l'errore si butta e il
messaggio dice "Updated repository git identity" (o "global") in ogni caso. Se `git config`
fallisce (`.git/config.lock` di un altro git, un `~/.gitconfig` non scrivibile, un repository
appena chiuso) l'utente crede di aver cambiato identità e i commit dopo escono con quella
vecchia. È anche l'unico pannello che scrive nel repository da solo: la regola di
`ARCHITECTURE.md` (sezione 6: i pannelli restituiscono azioni, `app.rs` chiama il core) e il lock
di scrittura del repository (2.2) qui non valgono. Trovato guardando gli scostamenti dalla
documentazione (9.10).

**Riproduzione**: letto il codice. Il caso del lock si prova a mano: `touch .git/config.lock`,
poi *Apply to Current Repository*.

**Correzione proposta**: il bottone restituisce un'azione (`request_identity_apply`, come
`request_lfs_action`) e `app.rs` la mette nella coda locale (`queue_local_job`) del repository,
o in un thread per `--global` senza repository; il messaggio dice l'errore di git, se c'è.

**Test**: e2e: con `.git/config.lock` presente, *Apply* lascia `user.name` com'era e il messaggio
di stato è un errore.

### 9.2 — `app.rs`: 16.932 righe · Basso

**Dove**: `crates/ctrlgit-ui/src/app.rs`.

**Cosa succede**: è il file più grande e più scoperto del progetto (fase 0: 3.825 righe scoperte,
fase 8: 4.073). Tre funzioni da sole fanno 6.858 righe: `ui()` (`app.rs:9022–12285`),
`render_prompt_modal` (`12639–15394`, un `match` su 44 dialoghi) e `logic()` (`8191–9021`, 27
cicli `try_recv`, uno per canale). Dentro `ui()` il ramo `AppTab::Graph` (`10496–11987`) è
lungo 1.492 righe. Una modifica a un dialogo o a un tasto apre sempre lo stesso file, gli
strumenti (rust-analyzer, diff, blame) lavorano su un file enorme, e lo stesso `git log` di
`app.rs` mescola tutto.

**Correzione proposta**: dividere in `app/`, a passi, ognuno un commit di solo spostamento:

| Passo | Nuovo modulo | Cosa ci va | Righe circa |
| :--- | :--- | :--- | ---: |
| 1 | `app/prompt_modal.rs` | `render_prompt_modal`, `PromptModal`, `DestructiveAction`, `destructive_question`, `run_destructive`, `run_each`, `DialogRun` (`app.rs:101–380`, `12391–15394`); è già una funzione libera con i suoi parametri | 3.300 |
| 2 | `app/messages.rs` | `logic()`; poi ogni ciclo `try_recv` diventa un metodo (`receive_refresh`, `receive_git_action`, ...) | 850 |
| 3 | `app/shortcuts.rs`, `app/top_bar.rs`, `app/status_bar.rs` | le parti di `ui()`: tasti (`9041–9452`), barra in alto con tab e zoom (`9453–9889`, `2655–3008`, `6343–6491`), barra di stato (`10034–10383`) | 1.700 |
| 4 | `app/graph_tab.rs` | il ramo `AppTab::Graph` di `ui()`: pannello dell'inspector e vista centrale | 1.500 |
| 5 | `app/actions.rs` | `dispatch_sidebar_action`, `handle_branch_action`, `run_drop_action`, `execute_palette_command` (`3905–4212`, `6958–7665`) | 1.100 |
| 6 | `app/conflicts.rs`, `app/refresh.rs`, `app/repo_tabs.rs`, `app/diff_requests.rs`, `app/bisect.rs`, `app/graph_search.rs` | i metodi del primo `impl` raggruppati per argomento (conflitti e merge tool, refresh, apertura e chiusura dei repository, richieste di diff, blame e storia, bisect, ricerca nel grafo) | 3.500 |
| 7 | `app/tabs.rs`, `app/ref_picker.rs` | le funzioni libere che disegnano le tab e il selettore dei ref (`15621–16255`) | 650 |

I test (`action_tests`, `tests`: 860 righe) seguono il codice che provano. Alla fine `app.rs`
tiene la struttura, `new`/`from_context`, il resto di `ui()` e i metodi piccoli: circa 3.000
righe. Il passo 1 da solo toglie un quinto del file con il rischio più basso. Restano fuori, da
decidere dopo: i 216 campi di `CtrlGitApp` (si potrebbero raggruppare per argomento come
`RepoView`) e i 57 canali (un solo canale con un `enum` dei messaggi).

**Test**: nessuno nuovo: la suite intera dopo ogni passo; `git diff --color-moved=dimmed-zebra`
deve mostrare solo righe spostate e le righe `use`.

### 9.3 — `ops.rs`: 8.241 righe · Basso

**Dove**: `crates/ctrlgit-core/src/ops.rs`.

**Cosa succede**: tutte le operazioni git dell'app in un file: 197 funzioni pubbliche, 73
private, quattro moduli di test interni (`editor_name_tests`, `platform_tests`, `tests` di 968
righe, `rerere_and_lfs_tests`). Le sezioni ci sono già, ma solo come commenti (`// --- Remote
Management Operations ---`, `ops.rs:7481`), e in ordine sparso: le operazioni sui remoti sono a
`ops.rs:13` e a `7481`, quelle sullo stash a `1226` e a `2633`.

**Correzione proposta**: `ops.rs` diventa `ops/mod.rs` con un `pub use` per ogni sottomodulo:
l'API resta la stessa (`ctrlgit_core::ops::push`, `ctrlgit_core::push` per il `pub use ops::*`
di `lib.rs`), nessun file della UI cambia. I sottomoduli, dalle sezioni di oggi:

| Modulo | Cosa | Righe di oggi |
| :--- | :--- | :--- |
| `remote` | fetch, pull, push, lease, gestione dei remoti | `13–494`, `7481–7630` |
| `branch` | checkout, fast-forward, creare, rinominare, cancellare branch, autostash | `495–755` |
| `tag` | tag, firme, tag remoti | `756–1035` |
| `replay` | merge, rebase, reset, cherry-pick, revert, `replay_commits` | `1036–1225` |
| `stash` | stash | `1226–1319`, `2633–2747` |
| `operation` | operazione in corso: dettagli, passi, continue, abort, skip, lock rimasti | `1389–2001` |
| `conflict` | conflitti: versioni, risoluzione, marker, `LineEnding`, rerere | `2002–2632`, `7820–7925` |
| `index` | stage, unstage, discard, assume-unchanged, skip-worktree, commit | `2748–3117` |
| `submodule` | submodule | `3118–3203` |
| `diff` | diff dei file, dei commit e di Compare, contesto | `3204–3599`, `4122–4316` |
| `patch` | hunk e righe selezionate, export e apply di patch, archivi | `3600–3996`, `7631–7819` |
| `gitignore` | `.gitignore` | `3997–4121` |
| `undo` | undo e redo | `4343–4586` |
| `reword` | reword e riscrittura dei commit | `4587–4902` |
| `worktree` | worktree | `4903–5162` |
| `file` | blame, file del repository, storia di un file | `5163–5568` |
| `tools` | terminale ed editor esterni | `5569–5987` |
| `clone` | clone | `5988–6249` |
| `lfs` | Git LFS | `7926–8177` |

Le funzioni private usate da più moduli (`not_an_option`, `git_exec_paths`, `short_hash`, ...)
vanno in `ops/mod.rs` come `pub(super)`. I test interni seguono il loro modulo. È il primo da fare
fra le quattro divisioni: è nel core, è meccanico, e l'API non cambia.

**Test**: la suite intera; `cargo doc -p ctrlgit-core` per i link `[`...`]` della documentazione.

### 9.4 — `conflict_merge.rs`: 6.433 righe · Basso

**Dove**: `crates/ctrlgit-ui/src/inspector/conflict_merge.rs`.

**Cosa succede**: l'editor dei conflitti a tre vie: lo stato e le scelte (`ConflictEditorState`,
`157–1160`), l'allineamento delle righe e del testo risultato (`1162–1662`), le risposte
dell'AI (`309–675` dentro l'`impl`, `1663–1996`), la ricerca (`2046–2395`), il disegno
(`2396–3730`) e 2.702 righe di test (`3731–6433`, 69 test).

**Correzione proposta**: `inspector/conflict_merge/` con `mod.rs` (tipi pubblici e
`render_conflict_merge`), `state.rs` (scelte e testo risultato), `layout.rs` (righe allineate,
`OutputLayout`, `OutputSync`), `ai.rs` (un secondo `impl ConflictEditorState` con i metodi
`ai_*`, `AiNote` e il suo disegno), `find.rs` (`MergeFind`, i due `CodeDocument`, `render_find`),
`render.rs` (pannelli, intestazioni, righello, editor del risultato) e `tests/` divisi allo
stesso modo (scelte, allineamento, scorrimento, AI, ricerca).

**Test**: la suite intera.

### 9.5 — `settings.rs`: 5.058 righe · Basso

**Dove**: `crates/ctrlgit-ui/src/settings.rs`.

**Cosa succede**: la pagina Settings intera: categorie e stato (`17–414`), la barra laterale e il
contenuto (`415–858`), i controlli comuni (`card_frame`, `setting_*_row`, `859–1145`) e 13
sezioni, le più lunghe *General* (550 righe), *Git LFS* (400), *AI Assistant* (380),
*Integrations* con i due form (600). Le sezioni sono funzioni libere che prendono `config` e
`state`: si spostano senza toccarle.

**Correzione proposta**: `settings/` con `mod.rs` (stato, categorie, sidebar, contenuto),
`widgets.rs` (i controlli comuni), e un file per gruppo di sezioni: `general.rs` (generale,
backend git, eseguibile, date, conferme), `git.rs` (identità, merge tool, editor, fine riga,
submodule e worktree), `appearance.rs` (aspetto, grafo, diff e blame), `lfs.rs`,
`shortcuts.rs` (la tabella `SHORTCUTS` e la sua pagina), `ai.rs`, `integrations.rs`.

**Test**: la suite intera (`settings` ha già i suoi e2e in `e2e_tests/settings.rs`).

### 9.6 — Codice morto in `ctrlgit-ui` · Basso

**Dove** e **Riproduzione**: con `pub mod` → `mod` in `lib.rs` (tolto subito dopo),
`cargo check -p ctrlgit-ui --lib` segnala quello che nessuno usa fuori dai test. `ctrlgit-ui` ha
tutto `pub`, ma solo `CtrlGitApp` serve all'app: così il compilatore non vedeva niente.
- **Azioni mai create, con il loro ramo in `app.rs`**: `SidebarAction::PruneAllRemotes`,
  `ApplyPatchPrompt`, `ExportWorkingPatchPrompt`, `PruneWorktrees` (`sidebar/mod.rs:85–104`;
  rami in `app.rs:7364–7414`); `GraphAction::ForceDeleteBranchPrompt` e `DeleteRemoteBranch`
  (`graph/canvas.rs:1378`; `app.rs:11752`, `11761`); `InspectorAction::OpenLocallyIgnoredModal`
  (`inspector/mod.rs:65`; `app.rs:10684`, che per di più legge con git sul thread UI). Nessuna è
  mai stata creata, in tutta la storia (`git log -G`). Le prime tre e l'ultima hanno un'altra
  strada (palette dei comandi). *Prune Worktrees* no: `ops::worktree_prune` non si raggiunge da
  nessuna parte dell'app.
- **Funzioni mai chiamate**: `icons::file_status_name`, `code_view::byte_at_pos`,
  `branch_menu::is_tag_muted` (il canvas ne ha una copia in una closure,
  `graph/canvas.rs:1735`), e tre colori della palette calcolati e mai letti
  (`bg_selected_inactive`, `focus_border`, `purple_fill`, `theme.rs:719–724`).
- **Solo per i test, ma compilate nell'app**: `CtrlGitApp::handle_sidebar_action` (con
  `#[allow(dead_code)]`, `app.rs:6949`), `graph::compute_graph_lanes`, `diff_view::parse_diff` e
  `ParsedHunk`, `file_tree::render_tree_node` e `render_repo_tree_node`,
  `code_view::word_occurrences` e `contains_word`; `syntax::highlight_lines*` servono solo
  all'esempio `bench_syntax`.

**Correzione proposta**: togliere le varianti e i loro rami, le tre funzioni e i tre colori;
`#[cfg(test)]` per gli elementi solo dei test che stanno nel loro modulo (`handle_sidebar_action`
senza più `allow`). Per *Prune Worktrees* decidere se offrirlo (un comando della palette, come
*Prune All Remotes*) o togliere anche `worktree_prune` dal core. `lib.rs` resta con i `pub mod`
(i test di integrazione e l'esempio li usano).

**Test**: clippy e la suite; nessun test nuovo.

### 9.7 — API pubblica di `ctrlgit-core` · Basso

**Dove**: `crates/ctrlgit-core/src/lib.rs` e i moduli.

**Cosa succede**: tutti i 26 moduli sono `pub mod` e dieci sono anche ripresi alla radice con
`pub use x::*`. Contando gli usi di ogni elemento `pub` (fuori dai moduli di test) nella UI,
nell'app e nei test di integrazione:
- **7 mai usati da nessuno**, nemmeno dentro il crate: `AskpassServer::credential_endpoint`
  (`askpass.rs:426`), `ForgeProvider::item_name_plural` (`forge.rs:44`), `is_glab_installed`
  (`forge.rs:166`), `SignatureStatus::is_warning` (`types.rs:78`), `PullMode::setting_value`
  (`ops.rs:66`), `create_tag_annotated` e `create_tag_signed` (`ops.rs:785`, `791`). Essendo
  `pub`, il compilatore non li segnala.
- **16 usati solo dai test di integrazione** (`get_commits`, `search_commits`, `get_blame`,
  `get_compare_diff`, `rebase_continue`, `rebase_abort`, `cherry_pick`, `can_redo`,
  `get_file_content`, `discover_repos`, `parse_branches`, `parse_tags`, ...): API tenuta in vita
  dai test, mentre l'app usa altre funzioni (per esempio `continue_operation` invece di
  `rebase_continue`).
- **Circa 160 usati solo dentro il crate**: gli interni di `git/exec.rs` (`run_stoppable`,
  `git_exec_stream`, `GIT_CANCELLED`), di `inproc_cache.rs` (`put_*`), le costanti delle
  variabili d'ambiente di `askpass.rs`, `secrets::SecretStore`, ... Un numero indicativo: lo script
  conta le parole, e un tipo che compare nella firma di una funzione pubblica deve restare `pub`.
- I `#[doc(hidden)]` sono cinque. Quattro servono davvero a test di un altro crate
  (`use_keychain_service_for_tests`, `get_commit_detail_cli`, `get_file_diff_cli`,
  `pooled_repositories`). `WatcherHandle::ended_flag` (`watcher.rs:20`) lo usa solo il test del
  suo modulo: può essere `#[cfg(test)]`. Anche `AskpassQuestion::for_test` (`askpass.rs:236`)
  serve solo ai test di `askpass.rs`.
- I `pub use x::*` danno due nomi a ogni funzione, e la UI usa tutti e due
  (`ctrlgit_core::ops::split_remote_branch` e `ctrlgit_core::read_diff_images_raw_bytes`).

**Correzione proposta**: togliere i 7; i 16 restano se il test prova un comportamento che conta
(si possono portare sulle funzioni che l'app usa, una per volta, quando si tocca quel test);
`pub(crate)` per gli interni chiari (`git/exec.rs`, `inproc_cache.rs`, le costanti di
`askpass.rs`), un modulo per commit, e poi seguire gli avvisi `dead_code` che escono;
`#[cfg(test)]` per `ended_flag` e `for_test`. I `pub use x::*` restano: cambiarli tocca centinaia
di righe della UI per poco.

**Test**: clippy e la suite.

### 9.8 — Funzioni copiate · Basso

**Dove** (corpi uguali, trovati confrontando le funzioni di tutto il workspace):
- `split_remote_branch`: in `ops.rs:7618` (pubblica) e in `app.rs:15402` (privata, uguale riga
  per riga). `app.rs` usa la sua in `2586` e `2627`, quella del core in `7670`.
- `image_diff::format_bytes` (`inspector/image_diff.rs:246`) e `hex_diff::format_byte_size`
  (`ctrlgit-core/src/hex_diff.rs:183`): uguali.
- `git_output` e `git_stdout` in `e2e_tests/mod.rs` (`92`, `713`): uguali.
- La logica di `is_tag_muted` copiata in una closure del canvas (9.6).
- Nei test del core: 24 file su 28 hanno il loro `fn git(...)`, e `TestRepo` è copiato fra
  `worktree_submodules.rs` e `test_worktree_ops.rs`, `interrupted_ops.rs` e
  `ops_workflows_e2e.rs`.

**Correzione proposta**: una sola copia per le prime quattro (la UI usa quella del core). Per i
test un `tests/common/mod.rs` è possibile ma non urgente: gli helper differiscono di poco
(variabili d'ambiente, controllo dell'esito) e ogni file oggi si legge da solo.

**Test**: la suite.

### 9.9 — Commenti di documentazione sopra l'elemento sbagliato · Basso

**Dove**: un elemento nuovo inserito fra un commento `///` e il suo elemento si è preso il
commento; l'elemento di prima è rimasto senza, e quello nuovo ne ha due di seguito:

| Dove | Commento che si legge | Di chi è |
| :--- | :--- | :--- |
| `app.rs:605` | "(repository root, job result, follow-up) from the local Git worker." su `RewordScope` | `LocalJobResult` (`626`) |
| `app.rs:631` | due commenti su `DiffMessage`, il primo superato | `DiffMessage` |
| `app.rs:933` | "When the open diff is shown without its whitespace-only changes..." su `views_open` | `diff_whitespace_hidden` (`939`) |
| `app.rs:4403` | "Opens the interactive cherry-pick editor..." su `confirm_delete_remote_tag` | `open_cherry_pick_editor` (`4468`) |
| `app.rs:4555` | "Runs the plan of the open rebase editor..." su `cherry_pick_onto` | `start_rebase_editor` (`4567`) |
| `app.rs:15396` | "Whether a push failed because the remote branch has commits..." su `split_remote_branch` | `is_push_rejection` (`15512`) |
| `app.rs:15414` | "Whether a status-bar message says that something failed..." su `render_too_large_diff` | `is_failure_status` (`15464`) |
| `e2e_tests/mod.rs:282` | "Opens the repository with `config`..." su `open_trusted` | `open_with_config` (`295`) |
| `ops.rs:1331` | "Labels for the two merge sides..." su `short_hash` | `get_merge_side_labels`, che ne ha già uno nuovo |
| `ops.rs:4146` | "The files changed between `base` and `target`..." su `resolve_commit` | `get_compare_files` (`4182`) |
| `parse.rs:742` | "Arguments of the `git status` call..." su `hides_untracked_files` | `STATUS_ARGS` (`764`) |

Trovati con uno script che cerca due frasi di riassunto di seguito nello stesso blocco `///`
(59 candidati, controllati a mano). Possono essercene altri che lo script non vede.

**Correzione proposta**: rimettere ogni commento sul suo elemento; togliere il doppione di
`DiffMessage` e quello di `short_hash` (scrivendo per `short_hash` una riga sua).

**Test**: nessuno (`cargo doc` per controllare i link).

### 9.10 — Scostamenti fra `ARCHITECTURE.md` e il codice · Basso

**Dove** e **Cosa succede**:
- **Albero dei file** (sezione 2): mancano 14 moduli del core (`ai`, `avatars`, `forge`,
  `fuzzy`, `hex_diff`, `launch_env`, `mergetool`, `prefetch`, `remote_tags`, `text_diff`,
  `trust`, `git/discover`, `git/gitdir`, `git/inproc_cache`) e 15 della UI (fra cui
  `inspector/conflict_merge.rs`, il terzo file del progetto, `branch_menu`, `fit`, `terminal`,
  `avatars`, `inspector/image_diff`, `hex_diff`, `commit_info`, `operation_panel`, `panel_kit`,
  `word_completion`, `app/latest`, `app/reflog_view`, `app/repo_view`, `app/repo_work`).
  `modals/` cita un dialogo "open-repository" che non c'è e non la palette dei comandi che c'è;
  la cartella in cima si chiama `ctrlgit-app/`.
- **Cache dei repository** (5.10): "up to 8 recently left `RepoState`s"; nel codice
  `REPO_CACHE_SIZE = 16` (`app.rs:726`).
- **Patch delle righe selezionate** (3.4): descrive `build_selected_patch` con "the selected line
  numbers" e "a boolean indicating staging vs discarding"; oggi prende coppie `(hunk, riga)` e un
  `SelectedPatchMode` di tre valori. I comandi scritti hanno `--whitespace=nowarn`, che il codice
  non usa (`git apply --cached --recount -`, `ops.rs:3607–3640`), e manca l'unstage
  (`--cached --reverse`).
- **Pannelli** (sezione 6): "Panels never run Git commands themselves"; `settings.rs` lo fa
  (identità, 9.1; `get_autocrlf`/`set_autocrlf`, `2641–2685`).
- **Minori**: `safe_truncate_str` mostrato come `pub fn` (è privata) e il limite del log dato in
  caratteri (sono byte, `exec.rs:1251`); `git/parse.rs` descritto come "zero-copy" (i parser
  restituiscono `String` proprie).

**Correzione proposta**: correggere questi punti; per l'albero, elencare tutti i moduli con una
riga ciascuno, come oggi. Le divisioni di 9.2–9.5, se si fanno, cambiano di nuovo l'albero:
meglio aggiornarlo dopo, o insieme a ciascuna.

**Test**: nessuno.

### 9.11 — Scostamenti fra `DEVELOPMENT.md` e il codice · Basso

**Dove**: `docs/DEVELOPMENT.md`.

**Cosa succede**:
- "**Rust** 1.85 or newer": il workspace chiede 1.95 (`rust-version`, `Cargo.toml:12`, dalla
  correzione 0.1); con 1.85 Cargo si ferma subito.
- "**Git** 2.30+": il README chiede 2.35 dalla correzione 7.10.
- "CI runs **Test everything** on Linux, Windows and macOS for every push": la CI parte con un
  push su `main` o di un tag, con una pull request o a mano (`release.yml:3–8`), non con un push su
  un altro ramo (lo stesso fatto annotato nel piano per la fase 10).

**Correzione proposta**: 1.95, 2.35 (con la nota del README su 2.31), e "for every pull request
and every push to `main`".

**Test**: nessuno.

### 9.12 — L'allocatore dei benchmark vale per tutti i test di `ctrlgit-ui` · Basso

**Dove**: `app/e2e_tests/mod.rs:1090–1116` (`CountingAlloc`, `#[global_allocator]`, `live_mb`),
usato solo da `e2e_tests/bench.rs` (11 righe).

**Cosa succede**: come in 8.8: un allocatore globale vale per tutto il binario dei test di
`ctrlgit-ui`, quindi ogni allocazione di ogni test passa da un'operazione atomica su un solo
contatore condiviso fra i thread. Non misurato. Un binario a parte per i benchmark, proposto in
8.8, costa più del problema: i benchmark usano `Driver` e i campi privati di `CtrlGitApp`, che
esistono solo dentro il crate e sotto `cfg(test)`; un binario esterno li vorrebbe pubblici.

**Correzione proposta**: una feature di `ctrlgit-ui`, `heap-count`, mai attiva di default:
l'allocatore c'è solo con la feature, e senza i benchmark scrivono "heap: run with
`--features heap-count`" al posto dei MB. Il comando dei benchmark in `DEVELOPMENT.md` e nella
skill `performance` diventa `cargo test --release -p ctrlgit-ui --features heap-count --lib
bench_ -- --ignored --nocapture`. La CI non cambia (non attiva feature).

**Test**: i tempi dei test di `ctrlgit-ui` prima e dopo (`cargo test -p ctrlgit-ui --lib`, tre
giri ciascuno); un benchmark con e senza la feature su un repository di
`scripts/bench_repos.py`.

### Ordine proposto per le correzioni

1. **Piccole, un commit ciascuna**: 9.1 (comportamento), 9.6, 9.7 (le 7 funzioni e i
   `cfg(test)`; i `pub(crate)` dopo, un modulo alla volta), 9.8, 9.9, 9.11, 9.12.
2. **Divisioni**, ognuna in commit di solo spostamento: 9.3 `ops.rs` (core, API uguale, il più
   meccanico), 9.5 `settings.rs` (funzioni libere), 9.4 `conflict_merge.rs` (soprattutto i
   test), 9.2 `app.rs` a passi, cominciando da `render_prompt_modal`.
3. **9.10** per ultima, quando l'albero dei file è quello finale.

### Correzioni applicate (fase 9)

Approvate le correzioni piccole e le divisioni di `ops.rs` (9.3), `settings.rs` (9.5) e
`conflict_merge.rs` (9.4), e quella di `app.rs` (9.2), in sette passi; dopo, 9.10 sull'albero dei file
finale.

| Punto | Cosa è cambiato | Test |
| :--- | :--- | :--- |
| 9.1 | La pagina chiede (`request_identity_apply`, `IdentityScope`); `app.rs` mette le due scritture nella coda locale del repository (`apply_identity`, `JobFollowUp::IdentitySettings`), sotto il suo lock; la pagina mostra la risposta di git. Nome o email vuoti: rifiutati prima di git. `--global` senza repository aperto parte dalla cartella temporanea. | e2e `e2e_the_identity_applied_from_settings_says_when_git_refuses_it` (con `.git/config.lock`: messaggio d'errore, `user.name` uguale; senza: scritto) |
| 9.6 | Tolte le 7 varianti e i loro rami, `file_status_name`, `byte_at_pos`, `is_tag_muted`, i colori `bg_selected_inactive` e `purple_fill`, gli alias `RowLayout` e `LaneConnection` (trovati al secondo giro del controllo). `focus_border` resta: le visuals di egui leggono il campo, non la funzione. `handle_sidebar_action`, `word_occurrences` e `contains_word` sotto `#[cfg(test)]`. *Git: Prune Worktrees* nella palette (`USER_GUIDE.md` aggiornato, riga nel CHANGELOG). | e2e `e2e_the_palette_prunes_a_worktree_whose_folder_was_deleted` |
| 9.7 | Tolte le 7 funzioni; togliere `credential_endpoint` ha mostrato anche il campo `AskpassServer::credential_token`, letto solo da lei (tolto). `ended_flag` e `for_test` sotto `#[cfg(test)]` (con il campo `ended`). `pub(crate)` per quello che il crate solo usa in `git/exec.rs`, `git/inproc_cache.rs` e `askpass.rs`: nessun altro avviso. | clippy, la suite |
| 9.8 | `split_remote_branch` (la UI usa quella di `ops`, con il commento più preciso), `format_byte_size`, `git_stdout`: una copia ciascuna. | la suite |
| 9.9 | Gli 11 commenti tornati al loro elemento; i doppioni di `DiffMessage` e `short_hash` tolti. Lo script ora trova 48 candidati invece di 59, tutti frasi che continuano. | — |
| 9.11 | Rust 1.95, Git 2.35 (con la nota su 2.31), CI su pull request e push su `main`. | — |
| 9.12 | Feature `heap-count` di `ctrlgit-ui`: l'allocatore che conta c'è solo con lei; senza, i benchmark stampano NaN e lo dicono all'inizio. Comandi dei benchmark aggiornati in `DEVELOPMENT.md`, nella skill `performance` e nei commenti di `bench.rs`. | i 529 test di `ctrlgit-ui`: circa 16,6 s con l'allocatore, 14,1 s senza (due giri ciascuno, Linux); `bench_graph` stampa i MB con la feature e NaN senza |
| 9.3 | `ops.rs` → `ops/`: `mod.rs` (gli `use`, `not_an_option`, `needs_newer_git`, `config_bool`, un `pub use` per modulo) e 19 moduli (`remote`, `branch`, `tag`, `replay`, `stash`, `operation`, `conflict`, `index`, `submodule`, `diff`, `patch`, `gitignore`, `history`, `undo`, `reword`, `worktree`, `tools`, `clone`, `lfs`), da 92 a 729 righe; i quattro moduli di test nei loro file con lo stesso percorso (`ops::tests::...`). Solo spostamenti: le righe di prima e di dopo sono le stesse, a parte i separatori delle sezioni, le intestazioni `//!` e 17 `pub(super)` (10 funzioni, `FileHistoryParser` e tre suoi metodi, le tre varianti di piattaforma di `make_link`) su quello che serve a un altro modulo o ai test. L'API non cambia: nessun file fuori da `ops/` è cambiato, tranne i riferimenti nei documenti (README, `ARCHITECTURE.md`, skill `add-git-operation`) e il file di default di `bench_syntax` (ora `ai.rs`). | la suite; `cargo doc` senza link rotti |
| 9.5 | `settings.rs` → `settings/`: `mod.rs` (categorie, `SettingsState`, sidebar, contenuto; 895 righe) e `widgets.rs` (controlli comuni), `general.rs` (*General*, *Confirmations*, merge tool), `appearance.rs` (*Appearance*, *Graph View*, *Diff & Blame*), `git.rs` (*Git & Identity*, *Editor*, *Submodules & Worktrees*), `lfs.rs`, `shortcuts.rs`, `ai.rs`, `integrations.rs`, da 331 a 888 righe; i test in `settings/tests.rs`. Il merge tool resta in `general.rs`, che lo disegna (non in `git.rs` come proposto). Solo spostamenti, controllati come per `ops`: le sezioni diventano `pub(super)` per `mod.rs`, `ShortcutDef` per i test, `lfs_lock_owner_text` passa da `settings` con `pub(crate) use`. Aggiornati README, `ARCHITECTURE.md` e le skill `add-setting`, `add-git-operation`, `verify`. | la suite |
| 9.4 | `conflict_merge.rs` → `conflict_merge/`: `mod.rs` (tipi, costanti, colori; 181 righe), `state.rs` (il primo `impl ConflictEditorState`, le scelte e il testo risultato), `ai.rs` (un secondo `impl ConflictEditorState` con i metodi da `ai_request` ad `ai_low_to_review`, `AiNote` e il suo disegno), `layout.rs` (righe allineate, `OutputLayout`, `OutputSync`, il passaggio fra le coordinate delle tre zone), `find.rs`, `render.rs` (1.339 righe). I 69 test in `tests/`: `mod.rs` con gli helper comuni e cinque file per argomento (`picks`, `output`, `scroll`, `ai`, `find`). Solo spostamenti, controllati come per `ops`; i test, con un rientro in meno, hanno qualche riga che rustfmt ora tiene su una. Il prezzo: 123 `pub(super)`, quasi tutti campi di `OutputLayout`, `OutputSync` e `AiNote` che `render.rs` e i test leggono (61 in `layout.rs`). | i 69 test, `conflict_editor_e2e`, la suite |
| 9.2 (passo 1) | `app/prompt_modal.rs` (3.330 righe): `render_prompt_modal`, `PromptModal`, `DestructiveAction`, `DialogRun`, `LeaveTarget`, `destructive_question`, `run_destructive` e gli helper che solo loro usano (`listed_names`, `stash_index`, `reload_conflict_resolver`). `natural_order`, `run_each` e `conflict_editor` restano in `app.rs`, che li usa anche altrove. `app.rs`: 16.957 → 13.633 righe. Solo spostamento (le righe di prima e di dopo sono le stesse); 4 `pub(super)` (`DialogRun` e le tre funzioni che `app.rs` chiama); i tipi pubblici restano `app::PromptModal` e `app::DestructiveAction` con `pub use`. Aggiornati la skill `add-git-operation` e `ARCHITECTURE.md`. | la suite |
| 9.2 (passo 2) | `app/messages.rs` (850 righe): il corpo di `logic()`, ora `CtrlGitApp::run_logic`; `eframe::App::logic` lo chiama e basta (un `impl` di trait non si divide fra moduli). `app.rs`: 13.633 → 12.795 righe. Solo spostamento, lo stesso rientro. I 27 cicli `try_recv` restano come sono: farne un metodo ciascuno cambierebbe il codice, non lo sposterebbe, e si può fare dopo. | la suite |
| 9.2 (passo 3) | Tre parti di `ui()` diventano metodi, ognuno nel suo modulo: `app/shortcuts.rs` (426 righe, `handle_shortcuts`: i tasti e il tasto *indietro* del mouse), `app/top_bar.rs` (776 righe, `render_top_bar` e i metodi che solo la barra in alto usa: `stable_primary_tabs_width`, `transient_primary_tabs_width`, `render_primary_tabs`, `render_repo_tabs_bar`, `set_zoom_factor`, `render_zoom_controls`), `app/status_bar.rs` (358 righe, `render_status_bar`). In `ui()` restano il commento e la chiamata. `app.rs`: 12.795 → 11.284 righe. Solo spostamento, lo stesso rientro; le righe cambiate sono le firme, una `let ctx = ui.ctx().clone();` in `handle_shortcuts` e in `render_top_bar` (come in `ui()`), e 7 assegnazioni a `next_open_repo` / `next_close_tab` che diventano `*next_open_repo = ...` (i due metodi li ricevono `&mut`, come già `render_repo_tabs_bar`). 5 `pub(super)`: i tre metodi nuovi, `render_repo_tabs_bar` (chiamato da `ui()`) e `set_zoom_factor` (chiamato dai tasti). Le skill `add-git-operation` e `verify` ora mandano i tasti nuovi in `app/shortcuts.rs`. | la suite |
| 9.2 (passo 4) | `app/graph_tab.rs` (1.496 righe): il ramo `AppTab::Graph` di `ui()` (1.475 righe) diventa `render_graph_tab`, che chiama `render_inspector_panel` (il pannello dell'inspector e le `InspectorAction` che restituisce, 345 righe) e `render_graph_center` (la vista centrale: toolbar, banner, grafo o quello che lo sostituisce, 1.118 righe), poi segue un salto chiesto dal blame. Le due metà non hanno variabili in comune, quindi dividerle non cambia niente. In `ui()` il ramo è `AppTab::Graph => self.render_graph_tab(ui)`. `app.rs`: 11.284 → 9.811 righe. Solo spostamento, con 8 spazi di rientro in meno (rustfmt non cambia nessuna riga); le righe nuove sono le firme, i commenti `///` e una `let ctx = ui.ctx().clone();` in `render_graph_center`. I due `return` del ramo sono dentro chiusure, quindi non cambiano significato. | la suite |
| 9.2 (passo 5) | `app/actions.rs` (1.021 righe): quello che fanno le azioni dei pannelli. `dispatch_sidebar_action` (506 righe) con `handle_sidebar_action`, il suo ingresso per i test; `handle_branch_action` (109), `run_drop_action` (72) ed `execute_palette_command` (313). `app.rs`: 9.811 → 8.797 righe. Solo spostamento (le righe di prima e di dopo sono le stesse); 3 `pub(super)` (`dispatch_sidebar_action`, `handle_branch_action`, `run_drop_action`, che chiamano `ui()`, `graph_tab.rs` e i test e2e). Nessun test si sposta: `action_tests` prova `is_failure_status` e `is_push_rejection`, non queste funzioni. La skill `add-git-operation` ora dice dove si gestisce ogni `enum` di azioni (`app/actions.rs`, `app/graph_tab.rs`). | la suite |
| 9.2 (passo 6) | 78 metodi del primo `impl CtrlGitApp` (3.186 righe) raggruppati per argomento in sei moduli: `conflicts.rs` (744 righe: il banner e il pannello delle operazioni in corso, *Mark resolved*, *Restart*, il merge tool esterno, l'AI sui conflitti), `refresh.rs` (475: refresh, pagine della storia, fetch automatico, ref nascosti e solo), `repo_tabs.rs` (539: aprire, cambiare e chiudere i repository e la finestra), `diffs.rs` (974: diff, contenuto, blame e storia di un file, letti in background, le loro impostazioni, le patch di una selezione e le viste file, immagine, hex e storia), `bisect.rs` (199), `graph_search.rs` (293: la ricerca nel grafo e il filtro per percorso). Il modulo proposto `diff_requests.rs` si chiama `diffs.rs`: ci sono anche le funzioni che disegnano. Restano in `app.rs` la selezione dei commit e il loro dettaglio, le code dei lavori, la toolbar delle azioni, i dialoghi di remote, LFS, patch e PR. `app.rs`: 8.797 → 5.619 righe (il primo `impl` 2.536). Solo spostamento; il prezzo sono 78 `pub(super)`, tutti richiesti dal compilatore per i metodi che `app.rs`, un altro modulo o i test chiamano, e 3 firme che con `pub(super)` passano i 100 caratteri e rustfmt manda a capo (`continue_operation`, `mark_bisect`, `request_file_diff`). Un'unica correzione: il commento `///` sopra `render_path_filter_banner` era quello di `render_operation_banner` (che lo seguiva e non ne aveva); ora ognuno ha il suo. I test di `app.rs` (`tests`) restano dove sono. | la suite |
| 9.2 (passo 7) | Le funzioni libere che disegnano le tab in `app/tabs.rs` (200 righe: da `editor_tab_label` a `paint_tab_item`, con `TabStyle`) e il selettore delle revisioni del Compare in `app/ref_picker.rs` (444 righe: da `ref_match_rank` a `render_ref_picker`, con `RefChoice`). `app.rs` le importa (`use`) per i moduli che le chiamano, e `render_tab_item` e `top_bar_zone` restano `crate::app::...` con `pub(crate) use`: `top_bar.rs`, `compare_view.rs` e `toolbar.rs` non cambiano. 5 `pub(super)`. `app.rs`: 5.619 → 4.988 righe. Solo spostamento. **Alla fine**: `app.rs` tiene la struttura e i suoi tipi, `new`/`from_context`, il resto di `ui()` (circa 600 righe), la selezione dei commit, le code dei lavori, la toolbar delle azioni, i dialoghi di remote, LFS, patch e PR, e i test (`action_tests` e `tests`, 763 righe): 4.988 righe, non le 3.000 stimate, perché i test restano in `app.rs` e nessun gruppo di metodi restanti è abbastanza grande da farne un modulo. `app/` ha 20 file. Restano fuori, come previsto: i 216 campi di `CtrlGitApp` e i 57 canali. | la suite |
| 9.10 | `ARCHITECTURE.md`. **Albero** (sezione 2): rifatto sui file veri, un modulo per riga, compresi quelli che mancavano, i 19 moduli di `ops/`, i 20 di `app/`, `conflict_merge/` e `settings/`; la cartella in cima è `ctrlgit/`, `apps/ctrlgit` ha `build.rs` e `tests/askpass.rs`, `modals/` nomina la palette dei comandi e non più un dialogo "open-repository". Controllato con uno script: ogni percorso dell'albero esiste e ogni file sorgente vi compare (i test di `conflict_merge/tests/` con la loro cartella). **Cache dei repository** (5.10): 16 (`REPO_CACHE_SIZE`). **Patch delle righe** (3.4): coppie `(hunk, riga)`, `SelectedPatchMode` di tre valori, cosa diventa una riga non scelta in ogni modo, e i tre comandi veri (`--recount`, niente `--whitespace=nowarn`, l'unstage con `--cached --reverse`). **Pannelli** (sezione 6): dove si gestisce ogni `enum` di azioni dopo la divisione di `app.rs`, le richieste delle Settings prese da `ui()` (l'identità, dalla correzione 9.1), e l'eccezione che resta: la scheda *Git Line Ending Conversion* legge e scrive `core.autocrlf` da sé; più le letture dei pannelli (file sul thread della UI, con cache; git su thread propri). **Minori**: `safe_truncate_str` privata, il registro dei comandi taglia a 8.000 byte lo stdout e 4.000 lo stderr (i 100.000 erano quelli di un test) e tiene 120 comandi; `git/parse.rs` non più "zero-copy": i parser restituiscono tipi propri. `CtrlGitApp::logic` → `logic()` (`app/messages.rs`) nelle sezioni 4.5 e 5.4; la ricerca nel grafo rimanda ad `app/graph_search.rs`. Ogni file `.rs` e ogni nome aggiunto esiste nel codice. | nessuno (solo documentazione) |

## Ripresa dei punti corretti in parte o rimandati (2026-11-08)

Dei punti rimasti aperti si è scelto il gruppo che l'utente vede, con un lavoro contenuto: i due
difetti di layout delle note della fase 5, 2.8 (letture al clic), 6.5 (ricerca della palette) e
7.5 (aperture su Windows). Restano come sono, accettati: 3.5, 5.8, 6.2, 9.7, 8.6, 8.7. Restano da
fare su un'altra macchina o in un altro momento: 8.13 e il clic su 7.5 nella finestra su Windows, 7.2 e 7.11
su macOS, la copertura di `forge.rs` (0.8), le prestazioni dei conflitti da 20.000 righe (note
della fase 6). 8.13, 0.8 e i conflitti sono stati ripresi dopo, su Windows, con il bump di vt100:
vedi *Seconda ripresa* in fondo.

| Punto | Cosa è cambiato | Test |
| :--- | :--- | :--- |
| Layout (note della fase 5) | **Editor del rebase**: i pulsanti a destra, le scorciatoie a capo nella larghezza alla loro sinistra se restano almeno 420 punti, altrimenti su una riga intera sopra i pulsanti (con l'inspector aperto a 1280 punti erano una colonna di dieci righe); l'altezza del piede si misura a ogni frame (prima 64 fissi). **Settings**: versione, *Export…*, *Import…*, il bottone della cartella e *Reset Defaults* stanno sotto le categorie, fermi, quando tutte le categorie ci stanno sopra; in una finestra più bassa seguono le categorie nella lista che scorre, come prima. Le etichette sono più corte (*Export…*, *Import…*, 📁 sulla riga della versione) perché il piede resti basso. | e2e `e2e_the_rebase_editor_and_the_settings_fit_a_laptop_window` (1280×820, 1366×768, 1100×700; prima falliva con le scorciatoie sotto i quattro pulsanti); provato nella finestra su Xvfb a 1280×820, con e senza inspector |
| 2.8 | `app/click_reads.rs`: `read_then` fa la lettura su un thread e applica la risposta in `logic()`, se il repository è lo stesso; un panic nella lettura diventa un messaggio; il puntatore mostra l'attesa. Passano di lì: il piano del rebase interattivo (con il soggetto della base e se i commit sono pubblicati), il piano del cherry-pick, i commit di merge di un revert o cherry-pick (`replay_commits`, che sostituisce `ask_merge_parent`), il messaggio del dialogo *Reword*, la spunta *Amend* (scarta la risposta se nel frattempo è stata tolta o HEAD è cambiato), il reflog (scarta la risposta se nel frattempo si è scelto un altro ref) e il file di un commit nella vista file ("Reading the file…"). `Driver::settle` aspetta queste letture. Restano sul thread UI, come prima: il controllo di fiducia, il salvataggio di un conflitto e la lettura del file aperto nell'editor (dal disco; da git solo se il file non c'è più). | e2e `e2e_clicks_read_git_on_a_thread` (rebase, reword, amend, reflog: al ritorno della chiamata niente è aperto e una lettura è in corso; dopo, il dialogo o la lista); la suite; provato nella finestra (rebase interattivo, *Edit commit message…*, Reflog) |
| 6.5 | Ogni ricerca ricorda il suo testo e tutti i file trovati; un testo che comincia con quello precedente cerca solo fra quelli (una sottosequenza del testo lungo lo è anche del corto). Si ordinano solo i 150 mostrati. | `a_longer_pattern_searches_the_last_matches_and_finds_the_same` (stessi risultati, nello stesso ordine, della ricerca su tutti i file); misurato con 80.000 file (release): 3ª lettera 31 → 14 ms, 4ª 30 → 2,7 ms, 5ª 35 ms → 0,4 ms; la prima lettera resta ~50 ms (trova tutti i file) |
| 7.5 | Feature `shellexecute-on-windows` di `open` (aggiunge `dunce`, già nel lockfile). Le 9 aperture della UI passano da `crate::external::open`, che chiama `open::that_detached` su un thread; un errore torna alla barra di stato in `logic()`. `render_file_editor_view` non restituisce più l'errore. Non provato su Windows: la verifica della fase 7 dice che *Open Folder* apre la cartella stessa e che la chiamata blocca 0,4 s, che ora pesano sul thread. | `a_failure_comes_back_once`; clippy e la suite su Linux; su Windows 11 (vedi sotto) `open::that_detached` 5.4.4 con la feature, da un programma a parte, su una cartella: apre la cartella stessa (letta da `Shell.Application`), nessun processo PowerShell, 0,87 s a freddo e 0,29–0,44 s dopo |

### Verifica su Windows (2026-11-08, 94ed05c)

Windows 11 Pro 26300, con antivirus aziendale. `cargo fmt --all --check` e `cargo clippy --workspace
--all-targets --locked -- -D warnings` puliti (il codice sotto `cfg(windows)` compreso);
`cargo test --workspace --locked --no-fail-fast`: 1021 superati, 0 falliti, 9 ignorati in 36
binari (su Linux 1041: la differenza sono i test solo `cfg(unix)`). Fra questi
`on_windows_clis_are_looked_for_under_userprofile_with_their_extension`,
`e2e_the_rebase_editor_and_the_settings_fit_a_laptop_window`,
`e2e_a_merge_that_stops_on_conflicts_is_no_error_in_the_git_console` e
`e2e_the_reflog_list_follows_an_arrow_key_held_down`.

- **CLI di Claude**: `where.exe claude` non la trova; sulla macchina c'è solo Claude Desktop, che ne
  tiene una copia sua in `%LOCALAPPDATA%\Claude-Data\<pacchetto>\claude-code\<versione>\<hash>\claude.exe`.
  Il percorso cambia a ogni aggiornamento e CtrlGit giustamente non lo cerca. Poi installata la CLI
  (installer nativo, 2.1.319) in `%USERPROFILE%\.local\bin`, **fuori dal PATH**: `where.exe` non la
  trova, CtrlGit 0.15.0 (installer della release) sì; *AI Generate* su un repository di prova ha
  scritto con Claude il messaggio della modifica in stage. Su Windows la cartella della
  configurazione non segue la variabile `APPDATA`: per una prova isolata non basta cambiarla.
- **7.5**: confermato fuori dall'app (riga sopra). Le 9 aperture passano tutte da
  `external::open`; non restano chiamate a PowerShell né `explorer /select,`.
- **Non provato nella finestra** (la sessione non poteva comandare il desktop): i clic su *Folder*,
  *Reveal in File Manager*, *Reveal* e 📁, l'editor del rebase a 1280 px con e senza inspector, il
  footer delle Settings, Reflog e Ctrl+P su un repository grande. Il layout è coperto dall'e2e
  sopra, non a occhio.

### Seconda ripresa, su Windows (2026-11-08, da `a4106b2`)

Windows 11 Pro 26300 con antivirus aziendale, git 2.56.0.windows.4. Nessun commit: le modifiche
sono nel branch `claude/review-leftovers-837642`, da rivedere. `cargo fmt --all --check` e `cargo
clippy --workspace --all-targets --locked -- -D warnings` puliti; `cargo test --workspace --locked
--no-fail-fast`: 1052 superati (31 nuovi), 0 falliti, 9 ignorati in 36 binari.

| Punto | Cosa è cambiato | Test e numeri |
| :--- | :--- | :--- |
| 8.13 | Riprodotto: Git for Windows avvia il demone fsmonitor senza `CREATE_BREAKAWAY_FROM_JOB` (`compat/mingw.c`), quindi resta nel job del comando che lo ha avviato e `TerminateJobObject` lo fermava. Ora `Job::stop_all` legge i processi del job (`JobObjectBasicProcessIdList`) e li ferma uno a uno con `TerminateProcess`, tranne quelli la cui riga di comando (`NtQueryInformationProcess`, `ProcessCommandLineInformation`) esegue uno dei `GIT_DAEMONS`: `fsmonitor--daemon` e `credential-cache--daemon`. La lista si rilegge finché non porta processi nuovi (al più 20 giri); se non si legge, si ferma tutto il job come prima. `taskkill /T` dopo, come prima. Su Unix niente cambia: il demone fsmonitor esce da sé dal gruppo con `setsid()` quando parte con `--detach` (`builtin/fsmonitor--daemon.c`), il demone di credential-cache no, e lì un Cancel lo ferma ancora. Feature `windows-sys` aggiunte: `Wdk_System_Threading`, `Win32_System_Threading` (nessun crate nuovo nel lockfile). Regola nuova *Cancel* nella skill `git-semantics`; `USER_GUIDE.md` lo dice. | `a_cancelled_command_leaves_the_fsmonitor_daemon_running` (Windows e macOS: un alias `!git status; sleep 30` avvia il demone, Cancel quando `git fsmonitor--daemon status` lo trova; prima falliva su Windows, ora passa, 5 giri su 5); `a_cancelled_command_stops_what_outlived_its_parent` passa ancora (nessun `sleep` rimasto dopo); `the_daemons_git_leaves_running_are_recognised_by_their_command_line` |
| 0.8 | `forge.rs`: i token passano come argomento a `fetch_github_prs_via_rest`, `fetch_gitlab_mrs_via_rest` e `fetch_azure_devops_prs_via_rest` (`list_pull_requests` li cerca, come prima), così i test non leggono configurazione né portachiavi. Il ripiego con git di `checkout_pull_request` è `checkout_pull_request_with_git`, pubblico: i due test di `test_repo.rs` che lo provavano erano saltati sulle macchine con `gh` o `az` (questa ha `gh`) e ora girano ovunque. 39 test in `forge.rs` (prima 13): `pure_tests` (URL di ogni forma e provider, `origin`/`upstream`/primo remote anche dal `.git/config`, coordinate Azure, percent-encoding, endpoint e schema, base64, uscita di curl, HTML e titolo, ogni errore HTTP in parole, escape della config di curl, liste illeggibili e campi mancanti, filtri della lista REST di GitHub, liste Azure, i rifiuti prima di ogni richiesta) e `rest_tests`, contro un server HTTP su 127.0.0.1 che risponde quello che dice il test: *Test Connection* di GitHub, GitLab (`PRIVATE-TOKEN` solo dopo un 401) e Azure (i percorsi provati in ordine, il 401 che ferma la ricerca, `Basic :pat`), le liste delle tre forge con e senza token. Niente rete. Più `a_gitlab_merge_request_is_checked_out_and_then_moved_forward` in `test_repo.rs`. | `cargo llvm-cov -p ctrlgit-core` (solo i test di `ctrlgit-core`; la tabella sopra contava tutto il workspace su Linux): `forge.rs` **60,2% → 90,9% delle righe** (scoperte 644 → 212), funzioni 60,3% → 91,9%; `ctrlgit-core` 83,8% → 86,2%. Restano scoperte le chiamate a `gh`/`glab`/`az` di `list_pull_requests` e `checkout_pull_request`, e `get_saved_forge_token` oltre ai casi di `forge_env_tokens.rs` |
| Conflitti da 20.000 righe (note della fase 6) | Il bottone *Auto-resolve with AI* chiedeva a ogni conflitto se era aperto (`is_resolved` in un ciclo): ogni domanda confronta tutto l'output con il testo da cui è fatto il layout, per sapere se è ancora valido. Con un conflitto aperto il ciclo si fermava presto; con tutti risolti erano 500 confronti dell'intero file a frame. Ora usa il conteggio già fatto per il toolbar (`resolved < total`). | `bench_conflicts` (release, `big-conflicts`), prima → dopo (due giri): **tutto risolto, frame fermo 5,64 → 1,56 / 1,74 ms**; *Take all* 19,5 → 16,2 / 15,5 ms; fermo con i conflitti aperti 1,64 → 1,55 / 1,40 ms; scroll, apertura e salvataggio nel rumore (±15%). Test `a_frame_compares_the_whole_output_a_few_times_however_many_conflicts_are_resolved` (300 conflitti: meno di 20 confronti a frame; senza la correzione 307). I 3,1 ms "fermo" delle note erano su Linux, qui 1,4–1,6 ms. Non toccato: *pick e conflitto dopo* resta ~17 ms per 4 frame (ogni scelta ricostruisce l'output, O(file), dentro il budget di un clic) |
| vt100 0.16.2 → 0.18.1 (PR Dependabot #3) | La CI falliva per l'API: `Parser::new_with_callbacks` e `set_size` vogliono `NonZeroU16`, `Screen::size` li restituisce. `grid_size` fa la conversione (il cassetto chiede almeno 2 righe e 10 colonne; 1 è solo una guardia); il resize passa da `Parser::set_size`. Cambia quello che si vede: accorciando il terminale le righe sopra il prompt vanno nello scrollback e tornano quando si allunga (prima si perdevano le ultime righe). La PR #3 non è stata toccata. | `a_shorter_terminal_keeps_the_prompt_and_scrolls_back_the_lines_above`; i test del terminale e i tre e2e con una shell vera (`e2e_the_status_bar_terminal_runs_a_shell_in_the_repository_over_the_graph` e i due dei conflitti) |

### Terza ripresa, su Windows (2026-11-08, da `f3889a4`)

I punti rimasti aperti sono stati riverificati su `main` e decisi uno per uno con l'utente.
Corretti: 5.8 (la parte piccola), 8.6 (ancora in parte) e 8.7. Lasciati come sono: 3.5 (un nome
non UTF-8 non può nascere su Windows né su macOS; chiuderlo davvero vuol dire path come byte in
tutto il core) e 9.7 (si fa un modulo alla volta, quando lo si tocca per altro). Rimandati: 6.2
(prima una misura su un repository aziendale vero, su Windows) e 0.8 per gli altri moduli.

| Punto | Cosa è cambiato | Test e numeri |
| :--- | :--- | :--- |
| 5.8 | Ancora non riconosciuto: "Conflict resolved, but remaining conflicts could not be loaded: …" (`app/graph_tab.rs`, *Use version* e *Save* dell'editor dei conflitti). Ora dice "Resolved '<file>', but could not load the remaining conflicts: …", e `is_failure_status` riconosce ", but could not ". La `set_error` separata resta fuori: `set_status` ha 174 chiamate. | `failures_are_told_apart_from_other_status_news` (un messaggio in più) |
| 8.7 | La causa: costruita con `from_context(…, None, …)` l'app apre la cartella corrente, che per un test è il checkout di CtrlGit dello sviluppatore, e ci avvia il primo refresh (`git status`, `for-each-ref`, …); i due test finivano mentre quel refresh girava. Ora `app_with_no_repository` (in `app.rs`, `mod tests`) parte da una cartella vuota temporanea, aspetta la fine del primo refresh, poi chiude il repository; la cartella si toglie alla fine del test. | nextest, 3 giri dei due test: nessun LEAK, ogni git nella cartella temporanea, nessuna cartella rimasta |
| 8.6 | Con git le pagine da una riga si controllano solo senza filtro né ambito (ognuna chiede una lettura completa, cioè un refresh di una dozzina di processi); le altre dimensioni con tutti i filtri e gli ambiti, in process tutto come prima. Misura per combinazione: con git, pagine da una riga 15,7 s senza filtro, il resto della modalità git ~41 s; in process ~12 s in tutto. Per scendere ancora servirebbe un riferimento senza refresh (una lettura della sola storia, o la lettura in process come riferimento delle pagine lette con git). | il test da solo: **119 → 76–83 s** (due giri). Sotto `cargo llvm-cov nextest` prima della correzione durava 368 s. Nella suite completa il binario `history_pages` finisce in 99 s, prima dei test della libreria `ctrlgit-ui` (106 s): non è più lui a decidere la durata |

**Verifica** (Windows 11, antivirus aziendale): `cargo fmt --all --check` e `cargo clippy
--workspace --all-targets --locked -- -D warnings` puliti; `cargo test --workspace --locked
--no-fail-fast`: 1054 superati, 0 falliti, 9 ignorati in 36 binari. Il messaggio di 5.8 non è
stato provato nella finestra: serve un errore di git proprio dopo la risoluzione.

**Copertura rimisurata** (`cargo llvm-cov nextest --workspace --locked --no-fail-fast`, su
Windows: 1054 superati, 7 lenti, 2 leaky, poi corretti in 8.7). Righe: totale 86,2%,
`ctrlgit-core` 90,2%, `ctrlgit-ui` 84,8%. I moduli della tabella di 0.8 (prima Linux → ora
Windows, quindi non del tutto confrontabili per il codice `cfg(unix)` e `cfg(windows)`):
`sidebar/mod.rs` 68,3 → 70,7% (934 righe scoperte), `inspector/mod.rs` 66,5 → 71,1% (566),
`graph/canvas.rs` 75,4 → 74,3% (840), `terminal.rs` 74,1 → 74,4% (238), `reflog_view.rs`
64,6 → 65,3% (215), `avatars.rs` del core 70,9 → 70,5% (105), `ops/` 87,7 → 87,0% (697 su
5.376; `tools.rs` 67%, `worktree.rs` 76%). `app.rs`, ora diviso, è all'80,5% (741), e `app/` in
tutto al 74,9% (4.493 su 17.875). I buchi che contano sono due: `app/prompt_modal.rs` al 57,2%
(1.246 righe: i dialoghi e le conferme delle azioni che buttano lavoro) e `app/actions.rs` al
32,4% (668: le azioni dei menu della barra laterale). Sono il primo obiettivo quando si riprende
0.8.

**Riverificati e invariati**: 3.5 (il messaggio è in `ops/index.rs`), 6.2 (`branch_tree::build`
e `to_lowercase` di ogni nome a ogni frame in `sidebar/mod.rs`; le righe fuori dalla vista si
saltano), 9.7 (circa 130 nomi `pub` del core non nominati fuori dal crate, 97 funzioni: `forge.rs`
19, `ai.rs` 16, `config.rs` 15, `types.rs` 10; il conteggio è a parole, come la prima volta).

### Quarta ripresa: copertura dei dialoghi e delle azioni, su Windows (2026-11-08, da `ea0434d`)

Ripreso 0.8 per i due buchi indicati nella *Terza ripresa*. Report per riga con
`cargo llvm-cov nextest -p ctrlgit-ui --locked`; prima della modifica i due file avevano gli stessi
numeri della misura su `f3889a4`. Prima di scrivere i test, i rami scoperti sono stati scelti con
l'utente, in quattro gruppi.

| Gruppo | Cosa è cambiato | Test |
| :--- | :--- | :--- |
| Codice morto | La modale `PromptModal::ConflictResolver` (*Use current/incoming*, *Save resolution & stage*, *Abort merge*) non veniva mai aperta: nessuno la costruiva più dopo l'arrivo dell'editor dei conflitti. Tolte la modale (circa 270 righe), `reload_conflict_resolver` e i tre argomenti di `render_prompt_modal` che usava solo lei (`editor_command`, `line_ending`, `active_operation`). | — |
| Cancellazioni di ref | *Delete all local branches/tags on this commit* (grafo), la selezione multipla della barra laterale (branch, tag, un tag solo), *Delete remote branch* dal grafo, più branch remoti dalla barra laterale, *Delete remote tag*, *Push tags*. **Corretto**: i due *Delete all* del grafo scrivevano "Deleted 0/2 branches (errors: …)", che `is_failure_status` non riconosce, quindi un branch non mergiato rifiutato da `git branch -d` passava come notizia (la classe di 5.8). Ora passano da `run_each`, come la barra laterale: "Deleted branches: 0 of 2; not done: …". | `e2e_deleting_all_branches_on_a_commit_keeps_unmerged_ones_unless_forced`, `e2e_deleting_all_tags_on_a_commit_asks_first`, `e2e_sidebar_picked_branches_and_tags_are_deleted_after_confirmation`, `e2e_remote_branches_and_tags_are_deleted_on_the_remote_after_confirmation` (remoto bare) |
| Force push, squash/fixup | I due bottoni del dialogo *Confirm Force Push* non erano mai stati cliccati. Ora, con il commit di un collega mai scaricato, *Force with Lease* rifiuta e il remoto non cambia, mentre *Force* lo sovrascrive. *Squash* e *Fixup* di un commit lasciato su un altro (`CommitDropAction`) e *Create squash! Commit*. | `e2e_force_push_with_lease_refuses_a_colleagues_work_and_force_overwrites_it`, `e2e_a_commit_dropped_on_another_is_squashed_or_fixed_up_only_when_chosen`, `e2e_a_squash_commit_is_created_only_when_confirmed` |
| Azioni git dei menu | Merge per trascinamento in un branch che non è quello corrente, *Fast-forward* e *Rebase onto* dal menu del branch, *Remove worktree* senza forzare, *Lock*/*Unlock worktree*, *Branch from stash*. | `e2e_dropping_a_branch_merges_it_into_a_branch_not_checked_out`, `e2e_branch_menu_fast_forwards_and_rebases_the_current_branch`, `e2e_removing_a_worktree_with_changes_needs_force_and_a_lock_stops_it`, `e2e_a_branch_from_a_stash_takes_its_changes_and_drops_it` |

Ogni azione distruttiva è provata con Cancel o Esc (sul repository non cambia niente) e con la
conferma (l'azione avviene, controllata con git sul repository o sul remoto bare). Dove c'è una
modifica non committata, il test controlla anche che resti.

**Controllato con `git-semantics`**: *Rebase onto* dal menu (`ops::rebase`, cioè `git rebase
<onto>`) rifiuta con modifiche non committate ("cannot rebase: You have unstaged changes"),
mentre *Squash*/*Fixup* passano sempre `--autostash` e pull e checkout seguono le impostazioni
`ctrlgit.*.autostash`. Rifiutare è quello che fa git, e con `rebase.autoStash=true` nella
configurazione dell'utente il rebase passa e tiene la modifica: la regola "la configurazione
dell'utente vince" chiede di non forzare `--autostash`. Il test prova entrambi i casi; non si
cambia niente. Lo stesso vale per il merge per trascinamento in un branch non corrente: prima
`git checkout` (senza l'autostash di CtrlGit), poi `git merge`, e la modifica non committata
segue il checkout come farebbe git.

**Copertura** (righe, `cargo llvm-cov nextest -p ctrlgit-ui`, Windows):

| File | Prima | Dopo |
| :--- | :--- | :--- |
| `app/prompt_modal.rs` | 57,2% (1.246 scoperte su 2.914) | **78,8%** (557 su 2.623; 291 righe in meno tolte come codice morto) |
| `app/actions.rs` | 32,4% (668 su 988) | **40,8%** (585 su 988) |
| `ctrlgit-ui` | 84,8% (10.442 su 68.821) | 86,2% (9.584 su 69.197) |

In `actions.rs` restano scoperte soprattutto le voci che non lanciano git o che lo fanno per
altre strade già provate: copia del nome negli appunti, mute e solo, apertura di dialoghi, editor
e terminale esterni, le voci della palette che girano la stessa funzione del pulsante della
toolbar (Fetch, Pull, Push, Stage All, Unstage All), LFS, rerere, sottomoduli e pull request
(provati nel core o con altri test e2e).

**Durata**: gli 11 test nuovi durano 1,6–7,5 s ciascuno da soli e 8–30 s nella suite sotto
coverage, dove girano in parallelo agli altri. Il binario della libreria `ctrlgit-ui` con
`cargo test` è passato da 106 s a 115 s. La suite sotto `cargo llvm-cov nextest` è passata da
107 s a 130 s, ma lo stesso giro ha rallentato anche i test che c'erano già (il più lento,
`e2e_a_commit_deep_in_the_history_is_brought_into_view`, da 55 a 66 s), quindi una parte della
differenza è carico della macchina.

**Verifica** (Windows 11, antivirus aziendale): `cargo fmt --all --check` e `cargo clippy
--workspace --all-targets --locked -- -D warnings` puliti; `cargo test --workspace --locked
--no-fail-fast`: 1065 superati, 0 falliti, 9 ignorati in 36 binari.

### Quinta ripresa: la barra laterale misurata su Windows (2026-11-10, da `75cf905`)

Rimandato nella *Terza ripresa* in attesa di una misura su un repository vero, su Windows. Nuovo
benchmark `bench_sidebar` (`app/e2e_tests/bench.rs`): frame con il puntatore che si muove sul
grafo, ogni caso misurato alternando barra visibile e nascosta; la differenza fra le due mediane
è la barra (layout, righe e tassellazione). Release, `--features heap-count`, due giri.

| Caso | GIMP (59.515 commit; 1 branch locale, 1.099 remoti, 292 tag): barra / frame | Sintetico (3.200 locali, 5.000 remoti, 1.199 tag su commit diversi): barra / frame |
| :--- | :--- | :--- |
| Sezioni di default (LOCAL e REMOTE aperte) | 0,48–0,50 / 0,93 ms | 2,13–2,20 / 2,8 ms |
| Anche TAGS aperta | 0,50 / 0,93 ms | 2,15–2,19 / 2,8 ms |
| Filtro "a" | 0,48 / 0,92 ms | 2,5–4,0 / 3,2–5,0 ms |
| Filtro che non trova niente | 0,26 / 0,70 ms | 1,7–2,1 / 2,7 ms |

Il frame senza barra è 0,4–1 ms in entrambi. Su un repository vero la barra costa mezzo
millisecondo. Con 9.399 ref è 2,1 ms (1,8 su Linux) e, con un filtro scritto, il frame arriva
a 5 ms, sopra il budget di 4. L'ultima riga dice da dove viene: senza nessuna riga da mostrare
restano 1,7–2,1 ms, cioè il minuscolo di ogni nome, `branch_tree::build` e i controlli "tutti
nascosti" su ogni ref a ogni frame, non il disegno.

**Deciso con l'utente**: chiuso così, con questi numeri. La correzione che li toglierebbe (nomi
in minuscolo e alberi tenuti fra un frame e l'altro, ricostruiti quando cambiano i ref o il
filtro) resta nella skill `performance` fra i costi noti, con `bench_sidebar` per misurarla.

Il repository sintetico si rifà con `scripts/bench_repos.py history <dir> 30000 1` più 9.000 ref
aggiunti con `git update-ref --stdin`, ognuno su un commit diverso. Un primo giro con tutti i ref
sullo stesso commit dava 9,5 ms anche senza barra: è la riga del grafo con 9.399 etichette, un
caso che un repository vero non ha.
