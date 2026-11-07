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
