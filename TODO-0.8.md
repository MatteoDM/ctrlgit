# TODO prima del rilascio 0.8.0 — problemi rimasti dalla review

Documento per una sessione nuova, senza contesto. Elenca ciò che la review degli ultimi commit
ha trovato e **non** ha ancora corretto. Ogni voce dice dove, perché, come correggerla, come
provarla e quando è fatta.

## Stato (27/10/2026): voci 1–15 fatte, non committate

Misure in release su `big-history` con la config git isolata (`isolate_bench_config`), HEAD
`114e9b9` → working tree. Nessun altro benchmark peggiorato (compare, graph, conflicts ripetuti
più volte: le differenze rientrano nel rumore).

| | HEAD | dopo |
|---|---|---|
| diff 100k righe Unified, riposo / scroll | 5,31 / 5,82 ms | 2,31 / 2,70 ms |
| diff 100k righe Side by side, riposo / scroll | 5,43 / 6,71 ms | 2,15 / 2,90 ms |
| heap a fine `bench_workflows` | 38,6 MB | 33,0 MB |
| Ctrl+F nel diff 100k, un tasto (mediana) | 19,5 ms | ~9 ms |
| build release pulita / crate / binario | 334 s / 431 / 46,47 MB | 322 s / 406 / 46,31 MB |

- 1 `ParsedDiff` posseduto dentro `DiffLayout`; `parse_diff` resta pura (costruita da lì).
- 2 tolti `syntect`, `egui_extras`, `image` (eframe dipende già da `image` per l'icona).
- 3a `SettingsState::system_git`; 3b percorso applicato su Enter/perdita focus; 3c il lettore
  in-process declina se il git scelto elenca altri file di config di sistema
  (`--show-scope`); `ConfigStamp` include i file di sistema trovati e il git scelto. Nota:
  gix con le opzioni di default **non** interroga il git binario (`git_binary: false`): legge
  solo la config di sistema (`/etc/gitconfig` su Unix, quella del git del PATH su Windows).
- 4 `render_diff_content` riceve `DiffViewOptions`. 5 messaggio e pulsante "Show Whitespace
  Changes"; il diff non si chiude se resta vuoto solo per gli spazi nascosti.
- 6 il cambio modalità toglie il layout dell'altra; vettori `shrink_to_fit`. 7 cache inline per
  blocco con limite in byte, blocchi troppo lunghi riconosciuti prima di copiare le righe.
- 8 `hit_test` una volta per frame. 9 `Arc::ptr_eq`, mappa `u32`. 10 benchmark isolati
  (`CTRLGIT_BENCH_USER_CONFIG=1` per la config utente). 11 commento spostato.
- 12 era il **Compare** a mostrare Next prima di Previous (riga right-to-left); l'header del diff
  era già giusto. Test sulle posizioni a schermo.
- 13 tolti `SplitRow`/`SplitSide`/`build_split_rows`/`split_rows_in`, test riscritti su
  `DiffLayout`. 14 USER_GUIDE corretta.
- 15a `find_all`: query senza spazi cercata una volta sul testo intero; con spazi, solo le righe
  che la contengono "come scritta" (spazi → `[ \t]+`). Resta ~20 ms per tasto quando la query
  trova un terzo delle righe (la selezione del match cerca anche le sue occorrenze).
- 15b la prima riga del grafo non è `WORKTREE`: un amend di HEAD era già visto. Il caso reale
  era un altro branch riscritto con stesso numero di commit e stessa prima riga: chiave con
  `graph_rows_epoch`.

## Stato di partenza

- Branch `main`. Ultimo commit: `3e40d71 fix(diff): fast unified ruler, header-like hunk lines,
  stable scroll and bounded layouts`. **Non pushato.** Versione nel `Cargo.toml`: `0.7.1`.
- Già corretto in `3e40d71` (non rifarlo):
  - ruler Unified per corsia;
  - righe `---`/`+++` dentro gli hunk;
  - scroll stabile dopo Esc o stage (`clear_selection`);
  - `selected_lines` derivato solo quando cambia;
  - layout legati al testo con `Weak<str>`;
  - cache `code_view::cached` a slot con limite di 64 MB e rilascio alla chiusura;
  - occorrenze cercate a fine trascinamento;
  - `prev_on_side` per `hit_test`.
- Suite: `cargo test --workspace --locked` → 383 test passati. Clippy: 121 warning, tutti
  preesistenti (non introdurne di nuovi, non correggerli in massa).

## Regole di lavoro (dalle skill del progetto, caricale)

- Skill da caricare: `performance` (prima di toccare qualsiasi cosa per frame o cache),
  `write-tests`, `verify` (prima di ogni commit), `add-setting` per la voce 3, `release` per
  l'ultima.
- **Rule 0 della skill `performance`**: un'ottimizzazione si misura prima e dopo in release sui
  repository grandi. Nessun altro numero deve peggiorare. Metti i due numeri nel messaggio di
  commit.
- Ogni bug corretto ha un test che **fallisce senza la correzione**. Verificalo: salva il diff
  della correzione, fai `git checkout` del file, lancia il test, poi `git apply` del diff.
- Non lanciare `cargo fmt --all` né `cargo clippy --fix` sul workspace.
- CHANGELOG `[Unreleased]`: solo funzionalità nuove o bug di cose già rilasciate in 0.7.1. Le
  correzioni a funzioni ancora non rilasciate (ruler, Compare, encoding, selezione) non si
  elencano.
- Niente commit, push o tag senza che l'utente lo chieda.

### Benchmark

```bash
python3 scripts/bench_repos.py history <scratch>/big-history     # pochi secondi
CTRLGIT_BENCH_REPO=<scratch>/big-history cargo test --release -p ctrlgit-ui --lib bench_workflows -- --ignored --nocapture
```

Numeri di riferimento su questa macchina Linux (diff da 100k righe, `huge.txt`):

| | v0.7.1 | HEAD (`3e40d71`) |
|---|---|---|
| Unified, a riposo / scroll | 7,06 / 7,49 ms | 5,76 / 6,83 ms |
| Side by side, a riposo / scroll | 7,33 / 7,99 ms | 6,79 / 7,40 ms |
| heap a fine benchmark | 26,6 MB | 38,5 MB |
| "huge diff shown" | 8 s | 8 s |

Gli 8 s dipendono da `diff.algorithm=histogram` nella config globale dell'utente
(`~/.config/git/config`); `git diff` stesso impiega circa 58 s su quel file. Vedi la voce 10.

Per trovare dove va un frame, si possono mettere temporaneamente stampe `Instant::now()` in
`render_scrolled_diff`. Così si è trovato il ruler. Rimuovile prima del commit, con
`git checkout -- <file>`.

---

## P1 — da fare prima del rilascio

### 1. `parse_diff` gira a ogni frame (≈3 ms dei 5,8 ms sul diff da 100k righe)

- **Dove**: `crates/ctrlgit-ui/src/inspector/diff_view.rs`. `render_diff_viewer` (~riga 109) e
  `render_diff_content` (~riga 136) chiamano `parse_diff(diff_text)` a ogni frame. Le
  `ParsedHunk<'a>` prendono in prestito `&str` dal testo.
- **Perché**: è O(righe) per frame, contro la Rule 2 (lavoro per frame O(visibile)). È il costo
  rimanente più grande, già elencato nella skill `performance` ("Known remaining costs").
- **Proposta**: un parse "posseduto" calcolato una volta per testo. Per esempio un
  `ParsedDiff { hunks: Vec<OwnedHunk> }`, dove ogni riga tiene `kind`, `old_num`, `new_num` e
  il `Range<u32>` dei byte nel testo invece di `&str`. Va messo nella cache `cached` (o dentro
  `DiffLayout`, che ha già il `Weak<str>` del testo) e letto dall'`Arc<str>` che il chiamante
  tiene vivo.
  - `DiffDoc`, `diff_cell`, `inline_ranges`, `touched_lines`, `DiffLayout::build` e
    `selected_changes` oggi usano `&[ParsedHunk]`: vanno adattati.
  - `parse_diff` è `pub` e la usano anche `tests/public_ui_e2e.rs`, `diff_content_heights`
    (Compare: una volta per diff, va bene) e i test interni. Tienila come funzione pura e
    costruisci l'owned da lì.
- **Test**: un test di conteggio, nello stile di `unified_view_draws_only_the_rows_in_view`, non
  può vedere il parse. Misura col benchmark: Unified a riposo deve scendere sotto ~3 ms senza
  peggiorare il side-by-side.
- **Fatto quando**: bench_workflows mostra il guadagno, nessun benchmark peggiora, numeri nel
  commit, skill `performance` aggiornata (togli la voce dai "Known remaining costs" e aggiorna
  la tabella).

### 2. Dipendenze inutilizzate: `syntect` ed `egui_extras`

- **Dove**: `Cargo.toml` del workspace (righe 21–22: `egui_extras` con
  `features = ["syntect", "image"]`, `syntect = "5.2"`) e `crates/ctrlgit-ui/Cargo.toml`
  (righe 13–14).
- **Perché**: nessun file `.rs` usa `egui_extras` o `syntect` (verifica con
  `grep -rn "egui_extras\|syntect" crates apps --include=*.rs`). `syntect` con le feature di
  default compila la libreria C oniguruma e il set di sintassi: tempo di build e dimensione del
  binario sprecati. La syntax highlighting non esiste, e README e USER_GUIDE ora lo dicono
  correttamente.
- **Proposta**: rimuovere le quattro righe e lanciare `cargo build --workspace` per aggiornare
  `Cargo.lock`. Nessun `.rs` usa `egui_extras::install_image_loaders`. Anche il crate `image`
  (in `crates/ctrlgit-ui/Cargo.toml` riga 16 e `apps/ctrlgit/Cargo.toml` riga 14) non compare in
  nessun `use image`/`image::`. Verifica se serve a eframe per l'icona della finestra
  (`apps/ctrlgit/src/main.rs`) prima di toglierlo; se non serve, rimuovilo nello stesso
  commit.
- **Test**: `cargo test --workspace --locked`, più un build release. Annota tempo di build pulito
  e dimensione di `target/release/ctrlgit` prima e dopo.
- **Fatto quando**: build e test verdi, `Cargo.lock` aggiornato, numeri nel commit. Niente voce
  nel CHANGELOG (non è visibile all'utente), salvo la dimensione del pacchetto se cambia molto.

### 3. Eseguibile git personalizzato (Settings → General → Performance)

Tre problemi, in `crates/ctrlgit-ui/src/settings.rs` (`render_git_executable_row`, ~riga 1377)
e `crates/ctrlgit-ui/src/app.rs` (`set_git_executable` chiamata a ogni frame, ~riga 3658).

**a. `which` a ogni frame se git non è nel PATH.**
- `settings.rs` ~riga 1432 chiama `find_system_git()` a ogni frame con le Settings aperte.
- In `crates/ctrlgit-core/src/git/exec.rs` `find_system_git` mette in cache (`OnceLock`) solo
  il successo: se git manca, rifà la ricerca nel PATH ogni volta. È contro la Rule 1.
- Correzione: mettere in cache anche il fallimento, con un `OnceLock<Option<PathBuf>>` o una
  cache in `SettingsState` aggiornata solo quando la pagina si apre.
- Test: unità su una funzione di cache, oppure contare le chiamate. Almeno un test che con
  Settings aperte per N frame la ricerca avvenga una volta.

**b. Il percorso viene applicato a ogni tasto.**
- Mentre l'utente scrive `/usr/lo…`, `config.git_executable_path` cambia, la config viene
  salvata e `set_git_executable` lo usa subito. I refresh in background lanciano un percorso
  incompleto: errori nella console, status rossi.
- Correzione: applicarlo (e salvarlo) solo su Enter, perdita del focus o scelta con Browse….
  Oppure applicarlo solo quando `git_executable_check` dice che il file esiste.
- Test: e2e in `app/e2e_tests.rs` (vedi
  `e2e_settings_can_disable_a_confirmation_and_the_action_runs_directly` per come si apre la
  pagina). Scrivi un percorso parziale e controlla che `find_git()` resti quello di sistema
  finché non lo confermi.

**c. Lettore in-process e config di sistema del git scelto.**
- `crates/ctrlgit-core/src/git/inproc.rs` `open()` (~riga 115) usa
  `gix::ThreadSafeRepository::open` con le opzioni di default. gix trova la "installation
  config" (system gitconfig) interrogando il `git` del PATH, non quello scelto in Settings. Se i
  due git hanno config di sistema diverse (per esempio un Git for Windows portatile), il lettore
  in-process può dare un risultato diverso da `git`. È contro la sezione 1a della skill
  `add-git-operation`: nessuna differenza osservabile, altrimenti `Err` e fallback a git.
  Inoltre `config_stamp` non include il file di config di sistema.
- Da investigare prima di correggere: quale file usa gix (`gix::path::env::installation_config`)
  e quale il git scelto (`<git> config --system --list --show-origin`). Proposta prudente: se
  l'eseguibile scelto non è quello del PATH e la sua config di sistema è un altro file, il
  lettore in-process declina (`Err`), oppure si apre il repo con le opzioni gix che puntano a
  quel file.
- Test: in `crates/ctrlgit-core/tests/inproc_setting.rs` o `inproc_vs_cli.rs`. Serve un git
  "diverso": basta uno script wrapper che imposta `GIT_CONFIG_SYSTEM` a un file con, per
  esempio, `diff.algorithm=patience`. Controlla che il risultato visibile sia quello di git.

---

## P2 — importanti, non bloccanti

### 4. La tinta del testo cambiato nel Compare ignora l'interruttore degli spazi

- **Dove**: `diff_view.rs` `render_unified` (~riga 1474) e `render_side_by_side_embedded`
  (~riga 1518) costruiscono `LayoutKey { ignore_trim_whitespace: false, .. }`. Il diff
  principale passa invece `options.ignore_trim_whitespace`.
- **Correzione**: `render_diff_content` riceve un `DiffViewOptions` (o il solo booleano) da
  `app/compare_view.rs` (~riga 960) con `self.config.diff_ignore_trim_whitespace`, e lo passa
  alle due funzioni.
- **Test**: come `the_words_that_changed_get_a_darker_tint_in_both_modes`, ma con
  `render_diff_content` e una riga che cambia solo nell'indentazione più una parola. Con
  l'opzione attiva l'indentazione non è tinta.

### 5. "Binary file or no differences." quando restano solo cambi di spazi nascosti

- **Dove**: `diff_view.rs` ~righe 101 e 128. `app.rs`: con gli spazi nascosti
  `hide_trim_whitespace_changes_mapped` restituisce `""` se il file ha solo cambi di spazi
  (`diff_whitespace_hidden`); `compare_view.rs` `read_diffs` fa lo stesso.
- **Correzione**: messaggio distinto, per esempio "Only whitespace changes at the start or end
  of lines (hidden)", con il pulsante ¶ per mostrarli. L'app sa che il diff grezzo non è vuoto
  (`diff_whitespace_hidden` è `Some((shown, raw, _))` con `shown` vuoto). Per il Compare serve
  un'informazione in più nella cache (un flag per path).
- **Attenzione**: `diff_close_if_empty` in `app.rs` chiude il diff se dopo uno stage diventa
  vuoto. Decidi cosa fare se è vuoto solo perché gli spazi sono nascosti (probabilmente non
  chiuderlo).
- **Test**: e2e con un file che cambia solo l'indentazione e il toggle spento: compare il nuovo
  messaggio.

### 6. Memoria con un diff enorme aperto (38,5 MB contro 26,6 MB di v0.7.1)

- **Dove**: la cache dei layout del diff tiene sia il layout Unified sia quello Side-by-side
  dello stesso file (id `("diff_layout", mode, file_path)`), più la cache `inline` di ciascuno.
- **Proposta**: quando si cambia modalità, togliere dalla cache il layout dell'altra modalità
  dello stesso file. Il cambio costa un rebuild (~2 ms su 100k righe, accettabile). In
  alternativa, valutare se `inline` può essere per blocco invece che per riga (voce 7).
- **Misura**: "heap at the end" in bench_workflows (il benchmark misura entrambe le modalità
  con il diff aperto).

### 7. `inline_ranges`: limite a numero di voci e costruzione dei testi prima del controllo di dimensione

- **Dove**: `diff_view.rs` `DiffLayout::inline_ranges` (~riga 485) e
  `crates/ctrlgit-core/src/inline_diff.rs` (`MAX_BLOCK_CHARS`, riga 23; controllo a riga 50).
- **Problemi**:
  1. La cache svuota tutto oltre 50 000 voci (righe, non byte). Con due blocchi da più di 25 000
     righe sullo schermo a turno, si ricalcola un blocco intero a ogni accesso.
  2. Per ogni blocco, `texts()` alloca le `String` di **tutte** le righe del blocco (con i tab
     espansi). Solo dopo, `inline_block_changes` vede che supera `MAX_BLOCK_CHARS` e restituisce
     "tutto cambiato". Su un blocco enorme è lavoro O(blocco) buttato.
- **Correzione**:
  - prima di costruire i testi, somma `line_text(..).len()` delle righe del blocco: se supera
    il limite (in byte è una stima per eccesso, va bene), metti direttamente `0..TO_LINE_END`;
  - cache per blocco (`HashMap<u32 block, Arc<(LineChanges, LineChanges)>>`) invece che per
    riga, con limite in byte.
- **Test**: unità su un blocco da più di 20 000 caratteri: nessuna stringa costruita oltre la
  soglia (oppure misurare il tempo del primo frame). Il comportamento visibile resta identico.

### 8. `hit_test` chiamato fino a 3 volte per frame

- **Dove**: `diff_view.rs` `paint_rows`, ~righe 798, 826 e 830: pressione, trascinamento e
  hover, ognuna con un `layout_no_wrap` della riga.
- **Correzione**: calcolare una sola volta `hit_test(ui, view, pos, None)` per frame e
  riusarlo. Quella con `Some(selection.side)` serve solo durante il trascinamento.
- **Test**: quelli esistenti di selezione (`cargo test -p ctrlgit-ui --lib inspector`) e gli e2e
  della selezione devono restare verdi.

### 9. `build_diff_selection_patch`: confronto dell'intero diff e mappa larga

- **Dove**: `app.rs` ~riga 2771: `Some((shown, raw, map)) if **shown == *diff` confronta tutto
  il testo. In `crates/ctrlgit-core/src/text_diff.rs` riga 54,
  `HiddenWhitespaceMap = Vec<Vec<Option<(usize, usize)>>>` usa 24 byte per riga.
- **Correzione**:
  - far ricevere a `build_diff_selection_patch` l'`Arc<str>` e usare `Arc::ptr_eq`;
  - la mappa può usare `u32` (`Option<(u32, u32)>` = 12 byte), oppure un `Vec<u32>` piatto con
    `u32::MAX` per `None`.
- **Test**: quelli esistenti di stage con gli spazi nascosti (vedi gli e2e del commit
  `ab1de2e`) e `shown_lines_map_back_to_the_lines_of_the_original_diff`.

---

## P3 — pulizia

### 10. I benchmark leggono la config git globale dell'utente

- `bench_workflows` (e probabilmente gli altri `bench_*`) gira con la `~/.config/git/config`
  reale: con `diff.algorithm=histogram` il "huge diff shown" vale 8 s. I numeri non sono
  confrontabili tra macchine.
- Valutare se impostare `GIT_CONFIG_GLOBAL=/dev/null` (o un file vuoto in temp) nel benchmark,
  oppure documentarlo nella skill `performance` accanto ai comandi. Attenzione: cambia i numeri
  di riferimento, quindi rimisura tutto.

### 11. Doc comment fuori posto in `settings.rs`

- Riga 1347: `/// Presets with their install status, the editable command, and what it resolves
  to.` sta sopra `render_git_backend_row` (che ha già il suo commento alla riga 1348). Va
  spostato sopra `render_merge_tool_card` (~riga 1464), a cui appartiene.

### 12. Ordine delle frecce incoerente

- Header del diff (`app.rs` ~righe 5516–5521): prima **Next Change** (giù), poi **Previous
  Change** (su).
- Compare (`app/compare_view.rs` ~righe 776–781): prima **Previous File**, poi **Next File**.
- Uniformare (consiglio: Previous poi Next, come VS Code e il Compare). Gli e2e cliccano per
  etichetta, quindi non si rompono, ma controlla `e2e_layout_survives_very_long_names` /
  `layout_problems` se cambia la larghezza dell'header.

### 13. Codice usato solo dai test

- `diff_view.rs`: `SplitRow`, `SplitSide`, `build_split_rows` e `split_rows_in` (~righe
  1570–1600) non hanno più chiamanti in produzione. Sono usati solo da
  `crates/ctrlgit-ui/tests/public_ui_e2e.rs` e da `test_parse_diff_and_split_rows` /
  `test_side_by_side_metrics_and_column_bounds`. `walk_split_rows` e `split_row_count` invece
  servono.
- Decidere: rimuoverli e riscrivere quei test su `DiffLayout` (righe sinistra/destra di
  `layout.rows`), oppure lasciarli come API di test documentandolo.

### 14. Frase imprecisa nella USER_GUIDE

- `docs/USER_GUIDE.md` riga 29 (tab Compare): "hides whitespace changes at line ends". Nasconde
  i cambi di soli spazi **all'inizio e alla fine** delle righe. Correggi in "hides changes that
  are only whitespace at the start or end of lines".

### 15. Da misurare (forse niente da fare)

- Ctrl+F: `find_all` ripercorre tutto il documento a ogni tasto della query (con
  `expand_tabs` per riga). Misurare su 100k righe. Se un tasto supera ~16 ms, cercare in
  incrementale o con debounce.
- `update_graph_search` (`app.rs`, ~riga 2222): ricalcola i risultati quando cambia la chiave
  `(query, rows.len(), hash della prima riga)`. Con modifiche locali la prima riga è
  `WORKTREE`, quindi la chiave non vede un refresh che riscrive la storia lasciando invariato
  il numero di righe (amend, reword, rebase). I risultati restano quelli vecchi, con hash che
  non esistono più. Verificare con un e2e (cerca, fai un amend del messaggio, controlla
  `graph_search_hits`). Se è così, aggiungere alla chiave un fingerprint dello stato (per
  esempio l'hash di HEAD o un epoch del refresh).

---

## Ultimo: rilascio 0.8.0 (skill `release`)

Dopo le voci P1 (e le P2 che l'utente vuole):

1. Versione **0.8.0**: ci sono funzionalità nuove (diff viewer riscritto, encoding, word wrap,
   Ctrl+F, frecce, read backend e git executable). Chiedi conferma all'utente.
2. Controlla `CHANGELOG.md` `[Unreleased]` contro `git log --oneline v0.7.1..HEAD`. Rinomina la
   sezione, aggiorna i link in fondo.
3. `cargo test --workspace --locked`, commit `chore: release v0.8.0`, push di `main`, dry run del
   workflow (`gh workflow run release.yml --ref main`; usa il `gh` di mise, perché
   `~/.local/bin/gh` si blocca).
4. **Chiedi all'utente prima del tag** `v0.8.0`.
