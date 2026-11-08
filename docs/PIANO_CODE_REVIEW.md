# Piano della code review completa (2026-11-07)

Piano scritto sul commit `11e4652` (dopo la v0.14.0). I risultati andranno in
`docs/CODE_REVIEW_2026-11.md`.

## Perché un'altra review

Fra il 26 ottobre e il 3 novembre il codice è già passato da quattro audit:

| Documento | Cosa copre |
| :--- | :--- |
| `CODEBASE_AUDIT_TODO.md` | bug interni di `ctrlgit-core` e `ctrlgit-ui` (2026-10-26) |
| `GIT_SEMANTICS_AUDIT.md` | aderenza a git e alle GUI professionali, 26 punti tutti corretti (2026-10-27) |
| `UX_AUDIT.md` | richieste di interfaccia |
| `REVIEW_COMPLETA.md` | review funzionale nella finestra reale, sezione per sezione (2026-11-03) |

Dopo l'audit dei bug sono arrivati **139 commit**. Dal 3 novembre ne sono arrivati **43**, con
circa 17.000 righe aggiunte in 58 file (immagini, AI, LFS, prestazioni della sintassi, clone su
Windows). La review deve quindi:

1. coprire gli aspetti che nessun audit ha guardato: sicurezza, concorrenza, robustezza,
   piattaforme, CI e manutenibilità;
2. ripassare il codice cambiato dopo gli audit.

## Metodo

- Ogni punto è scritto nello stesso formato degli audit precedenti: **Dove** (file:riga),
  **Cosa succede**, **Riproduzione**, **Correzione proposta**, **Test di regressione**.
- Gravità: **Critico** (perdita di dati, credenziali esposte, esecuzione di codice) · **Alto**
  (crash, risultato sbagliato senza avviso) · **Medio** (comportamento scorretto ma visibile,
  prestazioni) · **Basso** (pulizia, stile, manutenibilità).
- Stato di verifica, come in `GIT_SEMANTICS_AUDIT.md`: **Riprodotto** · **Verificato sul codice**
  · **Dedotto**.
- **Prima si fa la review, poi si correggono gli errori.** Alla fine di ogni fase si decide cosa
  correggere. Poi un commit per area, ciascuno con il suo test e preceduto da `/verify`.
- Le skill del progetto fanno da checklist: `git-semantics`, `performance`, `write-tests`,
  `verify`, `run-app`.

## Fasi

Ordinate per rischio. Le fasi 1, 2 e 3 sono indipendenti fra loro e possono girare in parallelo.
Le fasi 4–9 usano quello che emerge dalla 0 e dalla 1.

### 0. Baseline automatica

- `cargo clippy --workspace --all-targets` (le regole pedantic solo come report) e
  `cargo fmt --check`.
- `cargo audit` e `cargo deny`: vulnerabilità note, licenze, dipendenze duplicate.
- `cargo machete`: dipendenze inutilizzate.
- Copertura con `cargo llvm-cov`, per trovare i moduli senza test.
- Tempi della suite (945 test) per trovare i test più lenti.
- Già emerso: `.github/workflows/release.yml` lancia solo `cargo test`. Clippy, rustfmt e audit
  non girano mai in CI.

### 1. Sicurezza

L'app gestisce credenziali ed esegue comandi esterni.

- `askpass.rs`, `credential_cache.rs`, `secrets.rs`: come vengono salvati i segreti, la loro
  durata, i permessi, che non finiscano nei log, nella Git Console o nel crash log.
- I blocchi `unsafe` in `askpass.rs` e `git/exec.rs`.
- I 57 punti con `Command::new`: argomenti che possono sembrare opzioni (path o ref che
  iniziano con `-`, `--` mancante), variabili d'ambiente passate a git e ai processi figli.
- `mergetool.rs` (modello del comando esterno → iniezione nella shell) e `terminal.rs`.
- `ai.rs` e `forge.rs`: quali diff e quali token escono dalla macchina, verso chi, se sono
  redatti. Gestione HTTP e TLS, timeout.
- `avatars` (core e UI): richieste di rete, privacy delle email.
- File temporanei, cartella degli hook (`no_hooks_dir`), apertura di URL e file con `open`.

### 2. Concorrenza e ciclo di vita

- 51 thread avviati e 34 `Mutex`/`RwLock`: lock avvelenati (`lock().unwrap()`), deadlock,
  lavori che restano in esecuzione quando si chiude o si cambia tab.
- Race fra refresh, watcher (`watcher.rs`, `notify`), prefetch (`prefetch.rs`) e operazioni
  (`index.lock`).
- Chiamate git bloccanti dentro `update()` del thread UI.
- Cache (`git/inproc_cache.rs`, avatar, sintassi, immagini): un limite massimo e un proprietario
  per ciascuna.
- Annullamento delle operazioni lunghe (clone, fetch, push, LFS).

### 3. Robustezza e panic

- Classificare gli `unwrap`/`expect` fuori dai test. Il primo conteggio (131 in `ops.rs`, 61 in
  `app.rs`...) includeva i moduli di test: al commit `adb9bf0` fuori dai test sono **31** in
  tutto. Quelli dimostrabilmente sicuri restano, gli altri diventano errori.
- Un panic in un thread in background, dopo la fase 2, diventa un errore nella barra di stato;
  un panic sul thread dell'interfaccia chiude ancora l'app. La fase cerca soprattutto questi.
- Slicing per byte su stringhe UTF-8 (`git/parse.rs`, `inline_diff.rs`, `conflict_text.rs`,
  `hex_diff.rs`, `text_diff.rs`), overflow negli indici, path non UTF-8, output di git inatteso
  o troncato, file enormi o binari.
- `config.json` corrotto o di una versione futura.

### 4. Correttezza del core

Limitata al codice cambiato dopo gli audit (`git diff cf88e2b..HEAD`).

- `ops.rs` (6.800 righe), `repo.rs`, `git/inproc*.rs` (parità con la CLI, vedi
  `tests/inproc_vs_cli.rs`), `git/exec.rs`, `git/parse.rs`.
- `interactive_rebase.rs`, `bisect.rs`, `mergetool.rs`, LFS, worktree, `encoding.rs`.
- Su ogni azione che riscrive la storia o può perdere dati, la checklist della skill
  `git-semantics`.

### 5. Layer UI

- `app.rs` (14.600 righe), `inspector/conflict_merge.rs` (5.100), `settings.rs` (4.300),
  `sidebar/mod.rs` (3.700), `inspector/diff_view.rs` (3.700), `graph/canvas.rs` (3.600),
  `app/compare_view.rs` (2.400).
- Stato non invalidato dopo un refresh o un cambio di repository, ID egui duplicati,
  scorciatoie in conflitto, conferme sulle azioni distruttive, messaggi d'errore.

### 6. Prestazioni

- Skill `performance` e benchmark: costo per frame, avvii di processi git, accessi al
  filesystem, liste e diff virtualizzati.
- Misure su un repository grande (decine di migliaia di commit e file).

### 7. Piattaforme

- I blocchi `cfg(windows)` e `cfg(target_os = "macos")`: path e separatori, CRLF, flag di
  creazione dei processi, antivirus, Gatekeeper, askpass.
- Gli ultimi commit (`d02fb64`, `bbc198b`, `11e4652`) mostrano che i bug di queste piattaforme
  arrivano fino al rilascio.

### 8. Test

La CI è passata alla fase 10, l'ultima.

- Le lacune di copertura trovate nella fase 0, i test lenti o instabili.
- Organizzazione di `app/e2e_tests.rs` (12.400 righe alla stesura del piano).
- Dalla verifica su Windows: il test del portachiavi che cancella tutte le credenziali di
  CtrlGit.

### 9. Manutenibilità

- Proposte per dividere i file giganti (`app.rs`, `ops.rs`, `conflict_merge.rs`,
  `settings.rs`).
- Duplicazioni, codice morto, API pubblica di `ctrlgit-core`.
- Scostamenti fra `ARCHITECTURE.md` e `DEVELOPMENT.md` e il codice reale.

### 10. CI

Per ultima: si prova solo sui runner di GitHub, dopo un push.

- Clippy, `fmt --check` e `cargo deny` girano già (correzione 0.1); da rivedere su tre
  piattaforme: clippy solo su Linux ha lasciato 8 errori sotto `cfg(windows)` (7.15).
- La CI non parte sul ramo della review (solo push su `main`, pull request, *Run workflow*):
  il codice delle fasi 0–9 è passato dalla CI di Windows e macOS solo se qualcuno la lancia.
- Gli smoke test dei pacchetti non avviano il binario (Nota della fase 7).
- Il job *build* con la correzione 7.14 (`cargo fetch` prima di `cargo about`).

## Cosa resta fuori

Non si rifanno le verifiche già chiuse: i 26 punti di `GIT_SEMANTICS_AUDIT.md`, i punti corretti
di `CODEBASE_AUDIT_TODO.md` e le voci "OK" di `REVIEW_COMPLETA.md`. Si riprendono solo se il
codice che coprono è cambiato.

## Stato

| Fase | Stato |
| :--- | :--- |
| 0. Baseline automatica | fatta (2026-11-07): 2 punti medi, 7 bassi, nessun bug |
| 1. Sicurezza | fatta e corretta (2026-11-07): 4 punti medi, 3 bassi |
| 2. Concorrenza e ciclo di vita | fatta e corretta (2026-11-07): 1 punto alto, 6 medi, 5 bassi |
| 3. Robustezza e panic | fatta e corretta (2026-11-07): 2 punti alti, 2 medi, 4 bassi |
| 4. Correttezza del core | fatta e corretta (2026-11-07): 1 punto alto, 6 medi, 5 bassi |
| 5. Layer UI | fatta e corretta (2026-11-07): 1 punto alto, 5 medi, 2 bassi |
| 6. Prestazioni | fatta e corretta (2026-11-07): 3 punti medi, 3 bassi |
| 7. Piattaforme | fatta e corretta (2026-11-07): 3 punti medi, 8 bassi; verificata su Windows (2026-11-07): 3 medi e 2 bassi in più, corretti; macOS da confermare |
| 8. Test | fatta e corretta (2026-11-08, su Windows; verificata su Linux): 2 punti medi, 10 bassi |
| 9. Manutenibilità | fatta e corretta in parte (2026-11-08): 1 punto medio, 11 bassi; restano le divisioni di `app.rs`, `conflict_merge.rs`, `settings.rs` e `ARCHITECTURE.md` (9.10) |
| 10. CI | da fare |
