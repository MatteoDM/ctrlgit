# Specifiche Tecniche e Piano di Intervento: Bug e Disallineamenti nel Codebase CtrlGit

Questo documento costituisce la guida tecnica completa ed esaustiva per correggere tutti i bug, le incongruenze architetturali e i dati ignorati/dispersi identificati durante l'audit approfondito di `ctrlgit-core` e `ctrlgit-ui`.

Ogni sezione contiene:
1. **File e righe esatte** coinvolte.
2. **Diagnosi del bug e Riproduzione** (cosa accade e perché).
3. **Snippet di codice attuale (problematico)**.
4. **Implementazione / Soluzione proposta** con codice Rust pronto per l'implementazione e note sugli edge case.

---

## Stato (rianalisi del 2026-10-26)

Tutti i punti sono stati verificati sul codice e, dove possibile, riprodotti con `git` reale
prima di correggerli. Esito:

- **Confermati e corretti**: 1.1–1.4, 2.1, 3.1, 4.1, 5.1–5.7 (5.7 solo la parte sul thread UI),
  6.2 (solo `unstage_all`), 6.3, 6.4, 7.1 (2 e 3), 7.2, 8.1, 8.3, 8.4, 9.
- **Falsi positivi** (nessuna modifica necessaria):
  - **6.1** — `git restore --source=HEAD --staged --worktree` gira in modalità *no-overlay*: su un
    file aggiunto in stage (`A`/`AM`) esce con 0 e lo toglie da indice e disco. Il problema reale
    riguardava solo il vecchio nome di un rename (non nell'indice, quindi trattato come
    untracked), corretto in 1.4 con `ls-files --with-tree=HEAD`.
  - **6.2 (`unstage_files`)** — `git reset HEAD -- <path>` funziona anche prima del primo commit;
    fallisce solo `git reset HEAD` senza path (`unstage_all`), ora `git reset`.
  - **6.5** — `get_file_diff_cli` usa `git diff` (non `diff-tree`), e i `diff-tree` del codice
    hanno già `--no-commit-id`.
  - **5.7 (no-op)** — `stash_push_with_options` confronta già lo stash prima e dopo e restituisce
    errore se git non ne ha creato uno.
  - **7.1.1** — `git apply --cached` di una patch di creazione funziona su un file untracked: lo
    stage parziale era già corretto. Erano rotti unstage/discard parziali di file nuovi
    (`new file depends on old contents`) e lo stage di tutte le righe di una cancellazione (file
    lasciato vuoto invece che cancellato).
- **Ridimensionato**: **8.2** — con `git stash -u` reale il commit `w` mantiene il file tolto
  dall'indice, quindi lo stesso path non compare mai come `D` fra le modifiche e `A` fra gli
  untracked. La disambiguazione per path + status è stata comunque aggiunta (innocua) ed è
  coperta da uno unit test con un `CommitDetail` costruito a mano.
- **Note di implementazione**:
  - I diff dei rename passano sempre da `git diff -M -- <old> <new>` e non vengono messi in
    cache: il lettore in-process cerca un path con un solo nome, e gli stessi due commit nella
    vista commit (senza rename detection) elencano il nuovo nome come file aggiunto.
  - 5.2: un commit sparito dalle righe viene considerato "rimosso" solo se HEAD è cambiato, se
    era uno stash o se tutta la history è caricata, per non chiudere i dettagli di un commit
    finito oltre il limite di righe caricate dopo un fetch.
  - 5.5: la selezione passa al nuovo HEAD solo nella transizione da `changes > 0` a `0`.
  - 8.3: due insiemi di selezione (`selected_files` per Unstaged/conflitti,
    `selected_staged_files` per Staged); un click in una sezione azzera l'altra.
  - 9: rimossi la lettura del reflog di HEAD e di `remote get-url` dal refresh, i campi
    `recent_branches`, `github`, `pulls` di `RepoState` e i tipi inutilizzati (`Search`,
    `PullRequest`, `GitHubInfo`, `BranchLog`, `Comparison`, `Comparing`, `ComparedRef`,
    `CompareSide`, `CompareCommit`, `CompareView`, `RebaseStep`).
- **Test aggiunti**: `ops_workflows_e2e.rs` (unstage senza HEAD, pathspec letterali, diff,
  unstage e discard dei rename, patch parziali su file nuovi/cancellati, selezione fino al root
  commit), unit test in `types.rs`, e2e UI in `app/e2e_tests.rs` (Mark Bad, checkout tag dalla
  sidebar, selezione dopo commit totale, selezione per sezione, unstage di un rename, menu
  cartelle del tree Files). Il test e2e della multi-selezione ora si aspetta anche i file del
  root commit.

## Indice dei Task Operativi

- [x] **1. Gestione File Rinominati (`FileChange::old_path`)**
  - [x] 1.1 Visualizzazione `old_path -> path` nell'Inspector (Flat e Tree view) e header diff
  - [x] 1.2 Calcolo del diff per file rinominati in `inproc::worktree_file_diff`, `tree_file_diff` e CLI
  - [x] 1.3 `unstage_files`: ripristino atomico di `old_path` e `path` da `HEAD`
  - [x] 1.4 `discard_files`: ripristino di `old_path` e rimozione di `new_path`
- [x] **2. Sidebar & Navigazione Tag**
  - [x] 2.1 `SidebarAction::CheckoutTag`: vero checkout con `checkout_branch` invece di sola selezione nel grafo
- [x] **3. Bisect: Correzione Tasto "Mark Bad"**
  - [x] 3.1 `BisectPhase::NeedBad`: etichetta "Mark Bad", colore `danger()` e tooltip corretto
- [x] **4. File Tree: Menu Contestuale Cartelle**
  - [x] 4.1 "Expand Folder" / "Collapse Folder": mutazione corretta di `expanded_folders`
- [x] **5. Stato della Selezione e Transizioni Post-Azione (App.rs)**
  - [x] 5.1 Drop Stash / Clear All Stashes: pulizia `commit_detail` e ritorno a `show_working_changes()`
  - [x] 5.2 Branch from Stash: `JobFollowUp::Checkout` e pulizia stash eliminato
  - [x] 5.3 Reword, Commit Amend, Reset, Rebase: riallineamento selezione quando lo SHA scompare
  - [x] 5.4 Stash Apply / Pop con conflitti: transizione a `show_working_changes()` anche su errore
  - [x] 5.5 `show_working_changes()`: azzeramento `editor_file_path`, `conflict_editor` e flag `is_working_tree`
  - [x] 5.6 Commit all / Stash all: azzeramento selezione `WORKTREE` e selezione `HEAD` se `changes == 0`
  - [x] 5.7 `PromptModal::StashSave`: asincronicità sul worker thread (il rilevamento no-op esisteva già)
- [x] **6. Operazioni Git Core (`ops.rs`)**
  - [x] 6.1 ~~`discard_files`: gestione file nuovi staged (`A`/`AM`)~~ — falso positivo, vedi Stato
  - [x] 6.2 `unstage_all`: supporto ad unborn `HEAD` (`unstage_files` funzionava già)
  - [x] 6.3 `stage_files` / `unstage_files`: prefisso `:(literal)` contro problemi di globbing (`[id].tsx`)
  - [x] 6.4 Multi-commit con Root commit: uso dell'empty tree SHA invece di `hash^`
  - [x] 6.5 ~~`get_file_diff_cli`: aggiunta di `--no-commit-id`~~ — falso positivo, vedi Stato
- [x] **7. Diff View & Hunk Parziali (`diff_view.rs` & `ops.rs`)**
  - [x] 7.1 `build_selected_patch`: Nuovi (`A`/`?`) e Cancellati (`D`) gestiti nella patch (nessuna inibizione necessaria)
  - [x] 7.2 `refresh_selected_working_diff`: pulizia `diff_selection` al cambio `is_staged`
- [x] **8. UI Inspector: Stash Untracked & File Parzialmente Staged**
  - [x] 8.1 Stash Untracked Tree View: isolamento ID egui (`push_id`) e prefetch dei diff
  - [x] 8.2 `CommitDetail::is_untracked_file`: disambiguazione per path + status
  - [x] 8.3 Separazione selezione Staged vs Unstaged per file con modifiche in entrambe le sezioni
  - [x] 8.4 Menu contestuale ("Open in CtrlGit", "Copy File Path") in Commit Details Flat/Tree View e Conflicts
- [x] **9. Pulizia e Performance Core**
  - [x] 9.1 Rimozione reflog HEAD e check GitHub remoto ad ogni refresh se non usati

---

## 1. Gestione File Rinominati (`FileChange::old_path`)

### Diagnosi del problema
In `ctrlgit-core/src/types.rs:135`, la struct `FileChange` possiede il campo `pub old_path: Option<String>`. Il parser Git (`git/parse.rs:108-112`) lo valorizza correttamente estraendo il vecchio nome quando Git segnala un rename (`R  old.txt -> new.txt`). Tuttavia:
1. **UI:** L'inspector (`inspector/mod.rs`), il file tree (`inspector/file_tree.rs`) e il titolo del diff in `app.rs:5063` mostrano unicamente `file.path` (`new.txt`), nascondendo all'utente il vecchio percorso.
2. **Diff generato da zero:** Quando l'utente seleziona il file rinominato, `get_file_diff` riceve solo `new.txt`. In `inproc::worktree_file_diff` (quando il rename è in Staged) o `tree_file_diff` (in Compare o Commit Details), il backend cerca `new.txt` sia nella versione precedente che in quella nuova. Nel commit o nell'index precedente `new.txt` non esisteva (si chiamava `old.txt`), quindi la ricerca restituisce `None`. Il diff viene formattato come se l'intero file fosse stato creato da `/dev/null`, con tutte le righe verdi `+`!
3. **Unstage spezzato:** Quando l'utente clicca `Unstage` (`-`) sul file rinominato, la UI passa `file.path` a `ops::unstage_files`, che esegue `git reset HEAD -- new.txt`. Git toglie `new.txt` dall'indice lasciandolo come untracked (`?? new.txt`), ma `old.txt` resta marcato come cancellato nell'indice (`D old.txt`).
4. **Discard fallimentare:** Se il file ha status `RM` (rinominato e poi modificato nel worktree) e l'utente clicca Discard, `ops::discard_files` invoca `git restore --source=HEAD --staged --worktree -- new.txt`. Poiché in `HEAD` il file si chiamava `old.txt`, Git fallisce con:
   `error: pathspec ':(literal)new.txt' did not match any file(s) known to git`.

### File coinvolti
- `crates/ctrlgit-core/src/types.rs:135`
- `crates/ctrlgit-core/src/git/inproc.rs:536-573, 642-695`
- `crates/ctrlgit-core/src/ops.rs:1418-1425, 1430-1485, 1573-1724, 2045-2104`
- `crates/ctrlgit-ui/src/app.rs:2428-2452, 4747-4785, 5063`
- `crates/ctrlgit-ui/src/inspector/mod.rs:355, 1089, 1416, 1556`
- `crates/ctrlgit-ui/src/inspector/file_tree.rs:431, 690`

### Soluzione e Codice da Implementare
1. **Aggiornare `DiffSource` o `get_file_diff` per accettare `old_path`:**
   In `crates/ctrlgit-core/src/ops.rs`:
   ```rust
   pub fn get_file_diff(
       root: &str,
       source: &DiffSource,
       file_path: &str,
       old_path: Option<&str>,
       status: &str,
   ) -> AppResult<String>
   ```
2. **Aggiornare `inproc::worktree_file_diff` per `WorktreeDiff::Staged`:**
   In `crates/ctrlgit-core/src/git/inproc.rs`:
   ```rust
   WorktreeDiff::Staged => {
       let old_name = old_path.unwrap_or(path);
       let head_blob = head(&repo).and_then(|t| lookup_entry_by_path(&t, old_name));
       let index_blob = staged(&repo).and_then(|i| lookup_index_entry(&i, path));
       unified_diff(path, head_blob.as_deref(), index_blob.as_deref())
   }
   ```
3. **Aggiornare `unstage_files` per gestire il rename:**
   In `crates/ctrlgit-core/src/ops.rs`:
   ```rust
   pub fn unstage_change(root: &str, file: &FileChange) -> AppResult<()> {
       let mut paths = vec![format!(":(literal){}", file.path)];
       if let Some(ref old) = file.old_path {
           paths.push(format!(":(literal){}", old));
       }
       git_exec_paths(root, &["reset", "HEAD"], &paths)
   }
   ```
4. **Aggiornare `discard_files`:**
   Se un file da scartare ha `old_path: Some(old)`, oltre a ripristinare `old` da `HEAD`, rimuovere dal disco l'eventuale `path` nuovo se untracked.
5. **UI Rendering:**
   In `crates/ctrlgit-ui/src/inspector/mod.rs` e `file_tree.rs`, se `file.old_path.is_some()`, visualizzare `format!("{} → {}", file.old_path.as_ref().unwrap(), file.path)`.

---

## 2. Sidebar & Navigazione Tag (`SidebarAction::CheckoutTag`)

### Diagnosi del problema
Nella sidebar, facendo doppio clic su un tag o selezionando dal menu contestuale `"✓ Checkout Tag (detached)"`, viene inviata l'azione `SidebarAction::CheckoutTag(t.hash.clone())`.
In `crates/ctrlgit-ui/src/app.rs:4466-4471`:
```rust
// CODICE ATTUALE BUGGATO:
SidebarAction::CheckoutTag(hash) => {
    self.inspector_state.selected_file = None;
    self.inspector_state.diff_content = None;
    self.select_commit(hash);
    self.active_tab = AppTab::Graph;
}
```
L'azione si limita a selezionare il commit nel grafo senza invocare alcun comando Git di checkout! L'utente crede di aver fatto il checkout del tag in stato detached HEAD, ma il working tree e l'HEAD del repo rimangono inalterati.

### File coinvolti
- `crates/ctrlgit-ui/src/sidebar/mod.rs:1585-1587, 1614-1617`
- `crates/ctrlgit-ui/src/app.rs:4466-4471, 5358-5360`

### Soluzione e Codice da Implementare
1. In `crates/ctrlgit-ui/src/sidebar/mod.rs`, modificare l'invio passando il nome del tag anziché l'hash:
   ```rust
   // riga 1586 e 1615:
   action = Some(SidebarAction::CheckoutTag(t.name.clone()));
   ```
2. In `crates/ctrlgit-ui/src/app.rs:4466-4471`, allineare l'handler con quello del grafo (`GraphAction::CheckoutTag` a riga 5358):
   ```rust
   SidebarAction::CheckoutTag(tag_name) => {
       self.inspector_state.selected_file = None;
       self.inspector_state.diff_content = None;
       self.checkout_branch(&tag_name);
   }
   ```

---

## 3. Bisect: Correzione Tasto "Mark Bad" (`bisect_panel.rs`)

### Diagnosi del problema
In `crates/ctrlgit-ui/src/bisect_panel.rs:361-364`, quando una sessione bisect è avviata senza aver ancora specificato il commit difettoso (`BisectPhase::NeedBad`), il verdetto da assegnare al commit selezionato dall'utente è correttamente calcolato come `BisectVerdict::Bad`:
```rust
let pick_verdict = match view.phase {
    BisectPhase::NeedBad => BisectVerdict::Bad,
    _ => BisectVerdict::Good,
};
```
Tuttavia, nella funzione di rendering `commit_row` (righe 513-540), il bottone è cablato fisso con testo `"Mark Good"`, colore verde `success()` e tooltip `"Mark this commit as good: it did not have the problem"`:
```rust
// CODICE ATTUALE BUGGATO in bisect_panel.rs:513-516:
if mark == BisectMark::Pickable {
    let label = "Mark Good";
    let galley = painter.layout_no_wrap(label.to_string(), font_small(), success());
    // ...
```
Cliccando il bottone verde "Mark Good", l'app invia `BisectAction::Mark(pick_verdict, ...)`, che esegue `git bisect bad <hash>`!

### File coinvolti
- `crates/ctrlgit-ui/src/bisect_panel.rs:383-394, 513-541`

### Soluzione e Codice da Implementare
Passare `pick_verdict` alla funzione `commit_row` (o ricavarlo da `phase`):
```rust
fn commit_row(
    ui: &mut egui::Ui,
    commit: &BisectCommit,
    mark: BisectMark,
    pick_verdict: BisectVerdict,
    is_current: bool,
    selected: bool,
    now: i64,
) -> RowResponse {
    // ...
    if mark == BisectMark::Pickable {
        let (label, color, tooltip) = match pick_verdict {
            BisectVerdict::Bad => (
                "Mark Bad",
                danger(),
                "Mark this commit as bad: it contained the bug/regression",
            ),
            _ => (
                "Mark Good",
                success(),
                "Mark this commit as good: it did not have the problem",
            ),
        };
        let galley = painter.layout_no_wrap(label.to_string(), font_small(), color);
        let button = egui::Rect::from_min_max(
            egui::pos2(right - galley.size().x - 16.0, rect.top() + 3.0),
            egui::pos2(right, rect.bottom() - 3.0),
        );
        let pick = ui
            .interact(button, ui.make_persistent_id(("bisect_pick", &commit.hash)), Sense::click())
            .on_hover_text(tooltip);
        // ...
```

---

## 4. File Tree: Menu Contestuale Cartelle (`file_tree.rs`)

### Diagnosi del problema
In `crates/ctrlgit-ui/src/inspector/file_tree.rs:142-157`, il menu contestuale su una cartella nel file tree offre le opzioni per espandere o contrarre la cartella:
```rust
// CODICE ATTUALE BUGGATO:
if is_open {
    if ui.button("Collapse Folder").clicked() {
        ui.close(); // BUG: non rimuove da expanded_folders!
    }
} else {
    if ui.button("Expand Folder").clicked() {
        ui.close(); // BUG: non inserisce in expanded_folders!
    }
}
```
L'utente clicca ma la cartella non cambia stato. Subito sotto, le voci "Expand All Subfolders" e "Collapse All Subfolders" (righe 159-168) funzionano correttamente perché mutano `expanded_folders`.

### File coinvolti
- `crates/ctrlgit-ui/src/inspector/file_tree.rs:142-157`

### Soluzione e Codice da Implementare
```rust
if is_open {
    if ui.button("Collapse Folder").clicked() {
        expanded_folders.remove(path);
        ui.close();
    }
} else {
    if ui.button("Expand Folder").clicked() {
        expanded_folders.insert(path.clone());
        ui.close();
    }
}
```

---

## 5. Stato della Selezione e Transizioni Post-Azione (`app.rs`)

### 5.1 Drop Stash, Clear All Stashes & Branch from Stash
- **File:** `crates/ctrlgit-ui/src/app.rs:1081-1098, 4559-4575, 6500-6525`
- **Problema:** Quando l'utente elimina uno stash selezionato (`DestructiveAction::DropStash` o `ClearStashes`), oppure crea un branch da uno stash (`PromptModal::BranchFromStash`), Git elimina lo stash. Tuttavia, `self.commit_detail` e `self.selected_hashes` non vengono resettati, continuando a mostrare i dettagli dello stash eliminato. Inoltre `BranchFromStash` usa `follow_up: None` invece di `JobFollowUp::Checkout`.
- **Soluzione:**
  1. In `queue_destructive` per `DropStash` e `ClearStashes`, e in `PromptModal::BranchFromStash`, invocare `self.show_working_changes()`.
  2. Per `BranchFromStash`, impostare `follow_up: Some(JobFollowUp::Checkout { target: branch.clone() })`.

### 5.2 Reword, Amend, Reset & Rebase
- **File:** `crates/ctrlgit-ui/src/app.rs:3558-3594` (`RefreshOutcome::Full`)
- **Problema:** Quando un commit viene riscritto o scartato, il suo vecchio hash cessa di esistere in `new_state.rows`. La UI però non verifica se `self.commit_detail` punti a un commit ancora presente: l'inspector rimane bloccato su uno SHA fantasma o crasha alla richiesta del diff.
- **Soluzione:**
  All'arrivo di `RefreshOutcome::Full(new_state)`:
  ```rust
  if let Some(ref detail) = self.commit_detail {
      let hash_exists = new_state.rows.iter().any(|r| r.hash == detail.hash)
          || new_state.stashes.iter().any(|s| s.hash == detail.hash);
      if !hash_exists {
          self.commit_detail = None;
          self.selected_hashes.retain(|h| new_state.rows.iter().any(|r| &r.hash == h));
          if self.selected_hashes.is_empty() {
              self.show_working_changes();
          }
      }
  }
  ```

### 5.3 Stash Apply / Pop con Conflitti
- **File:** `crates/ctrlgit-ui/src/app.rs:3621-3623`
- **Problema:** Nel fix `1f2cb7c` c'è:
  ```rust
  if result.is_ok() && matches!(label.as_str(), "Apply stash" | "Pop stash") {
      self.show_working_changes();
  }
  ```
  Se l'applicazione dello stash incontra conflitti, Git esce con codice 1 (`result.is_err()`). Di conseguenza `show_working_changes()` **non viene eseguito**, e la UI rimane ferma sullo stash storico anziché mostrare all'utente i file conflitti nel working tree!
- **Soluzione:**
  Rimuovere `result.is_ok()` per i comandi di stash apply/pop:
  ```rust
  if matches!(label.as_str(), "Apply stash" | "Pop stash") {
      self.show_working_changes();
  }
  ```

### 5.4 `show_working_changes()` Incompleto
- **File:** `crates/ctrlgit-ui/src/app.rs:982-991` (confrontare con `app.rs:5538-5555`)
- **Problema:** Cliccare sul tab `Changes` o chiamare `show_working_changes()` non azzera `editor_file_path`, `conflict_editor`, `selected_files` o `diff_selection`, e non forza `is_working_tree = true` / `is_staged = false`. Se c'era un file aperto nell'editor interno, il tab `Changes` continua a visualizzare l'editor invece del grafo/modifiche.
- **Soluzione:**
  Riscrivere `show_working_changes()` in modo completo:
  ```rust
  fn show_working_changes(&mut self) {
      self.active_tab = AppTab::Graph;
      self.selected_hashes.clear();
      self.selected_hashes.insert("WORKTREE".to_string());
      self.commit_detail = None;
      self.multi_commit_detail = None;
      self.inspector_state.selected_file = None;
      self.inspector_state.diff_content = None;
      self.inspector_state.conflict_editor = None;
      self.inspector_state.selected_files.clear();
      self.inspector_state.diff_selection.clear();
      self.inspector_state.is_working_tree = true;
      self.inspector_state.is_staged = false;
      self.editor_file_path = None;
      self.graph_state.scroll_to_hash = Some("WORKTREE".to_string());
  }
  ```

### 5.5 Commit All / Stash All con `changes == 0`
- **File:** `crates/ctrlgit-ui/src/app.rs:3558-3594, 4838-4850`
- **Problema:** Quando si committano o si stashano tutte le modifiche pendenti, `new_state.changes == 0`. Nel grafo la riga `// WIP` sparisce, ma `selected_hashes` rimane `{"WORKTREE"}`. Nel grafo non risulta selezionato nulla e a destra l'inspector è vuoto ("0 file changes").
- **Soluzione:**
  In `refresh_rx`, se `new_state.changes == 0 && self.selected_hashes.contains("WORKTREE")`:
  ```rust
  if let Some(head) = new_state.rows.first() {
      self.select_commit(head.hash.clone());
  }
  ```

### 5.6 `PromptModal::StashSave` Sincrono sul Thread UI
- **File:** `crates/ctrlgit-ui/src/app.rs:6467-6490`
- **Problema:** A differenza di `QuickStash`, `PromptModal::StashSave` invoca `stash_push_with_options` sincronicamente nel render loop egui. Se il salvataggio impiega tempo, la UI si congela. Inoltre, se l'utente spunta `--staged` quando non ci sono modifiche in stage, Git restituisce status 0 e stampa `"No local changes to save"`, che la UI interpreta erroneamente come successo.
- **Soluzione:**
  Usare `*run = DialogRun::job(...)` per eseguire lo stash sul worker asincrono, e controllare l'output stdout: se contiene "No local changes to save", restituire un errore descrittivo.

---

## 6. Operazioni Git Core (`ops.rs`)

### 6.1 `discard_files` su File Aggiunti in Stage (`A` o `AM`)
- **File:** `crates/ctrlgit-core/src/ops.rs:1430-1485`
- **Problema:** `discard_files` determina se un file è "tracked" tramite `git ls-files -z`. Poiché `ls-files` legge l'indice, un file nuovo appena messo in stage (`git add new.txt`, status `A`) risulta "tracked". Poiché `has_head` è vero, il codice esegue:
  `git restore --source=HEAD --staged --worktree -- :(literal)new.txt`
  Questo comando fallisce perché in `HEAD` `new.txt` non esiste:
  `error: pathspec ':(literal)new.txt' did not match any file(s) known to git`.
- **Soluzione:**
  In `discard_files`, verificare se i file tracciati sono presenti in `HEAD`:
  ```rust
  // Verificare se il file esiste in HEAD
  let head_has_file = git_exec(root, &["cat-file", "-e", &format!("HEAD:{path}")]).is_ok();
  if head_has_file {
      run_or_one_by_one(root, &["restore", "--source=HEAD", "--staged", "--worktree"], &tracked)?;
  } else {
      // File nuovo nell'indice (A/AM): rimuovere dall'indice e cancellare dal filesystem
      run_or_one_by_one(root, &["rm", "--cached", "--force", "--ignore-unmatch"], &tracked)?;
      run_or_one_by_one(root, &["clean", "-fd"], &tracked)?;
  }
  ```

### 6.2 `unstage_files` e `unstage_all` su Unborn `HEAD`
- **File:** `crates/ctrlgit-core/src/ops.rs:1418-1425`
- **Problema:** In un repository appena creato (`git init`), prima del primo commit, `git reset HEAD` fallisce con:
  `fatal: ambiguous argument 'HEAD': unknown revision or path not in the working tree.`
  `discard_files` e `discard_all` controllano già `has_head`, mentre `unstage_files` e `unstage_all` no.
- **Soluzione:**
  ```rust
  pub fn unstage_files(root: &str, paths: &[String]) -> AppResult<()> {
      let has_head = git_exec(root, &["rev-parse", "--verify", "HEAD"]).is_ok();
      if has_head {
          git_exec_paths(root, &["reset", "HEAD"], paths)
      } else {
          git_exec_paths(root, &["rm", "--cached", "--force", "--ignore-unmatch", "-r"], paths)
      }
  }

  pub fn unstage_all(root: &str) -> AppResult<()> {
      let has_head = git_exec(root, &["rev-parse", "--verify", "HEAD"]).is_ok();
      if has_head {
          git_exec(root, &["reset", "HEAD"])?;
      } else {
          git_exec(root, &["rm", "--cached", "--force", "-r", "."])?;
      }
      Ok(())
  }
  ```

### 6.3 Mancanza di `:(literal)` in `stage_files` e `unstage_files`
- **File:** `crates/ctrlgit-core/src/ops.rs:1409-1421`
- **Problema:** Nei progetti moderni con route parametrizzate (es. `src/pages/[id].tsx`), le parentesi quadre vengono interpretate da Git come classi di caratteri glob. `discard_files` le protegge con `:(literal)`, ma `stage_files` e `unstage_files` passano i path grezzi.
- **Soluzione:**
  In `stage_files` e `unstage_files`, mappare ogni percorso con `format!(":(literal){path}")`.

### 6.4 Multi-Commit con Root Commit
- **File:** `crates/ctrlgit-ui/src/app.rs:3276-3286, 2385-2399, 4754-4758`
- **Problema:** Nella selezione multi-commit, per determinare la base del diff tra il commit più vecchio e il target:
  ```rust
  let base = oldest_row.parents.first().cloned().unwrap_or_else(|| format!("{}^", oldest_row.hash));
  ```
  Se il commit più vecchio è il root commit del repository, `parents` è vuoto e viene generato `{hash}^`, che è una revisione non valida. Git fallisce, il caricamento dei file fa fallback su `oldest..target` (perdendo le modifiche del root commit) e quando l'utente clicca un file, il diff fallisce mostrando `"Binary file or no differences."`.
- **Soluzione:**
  Se `oldest_row.parents.is_empty()`, usare l'empty tree SHA di Git:
  ```rust
  const EMPTY_TREE_SHA: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
  let base = oldest_row.parents.first().cloned().unwrap_or_else(|| EMPTY_TREE_SHA.to_string());
  ```

### 6.5 `get_file_diff_cli`: Aggiunta di `--no-commit-id`
- **File:** `crates/ctrlgit-core/src/ops.rs:1707-1715`
- **Problema:** Nel fallback CLI per il root commit o lo stash parent `^3`:
  ```rust
  git diff-tree -p --root <hash> -- <path>
  ```
  Senza il flag `--no-commit-id`, `git diff-tree` stampa l'hash del commit di 40 caratteri sulla prima riga dell'output, prima di `diff --git`. Questo corrompe l'inizio del diff per il parser.
- **Soluzione:**
  Inserire `--no-commit-id` negli argomenti del comando.

---

## 7. Diff View & Hunk Parziali (`diff_view.rs` & `ops.rs`)

### 7.1 `build_selected_patch` su Untracked (`?`), Nuovi (`A`) e Cancellati (`D`)
- **File:** `crates/ctrlgit-core/src/ops.rs:1835-2005` e `crates/ctrlgit-ui/src/inspector/diff_view.rs:424-456`
- **Problema:**
  1. Su file untracked (`?`), la UI permette di selezionare righe e cliccare "Stage Selected Lines" o "Discard Selected Lines", ma `git apply --cached` fallisce perché il file non è tracciato nell'indice.
  2. Su file nuovi (`A`) con `--- /dev/null`, lo scarto o l'unstage parziale delle righe converte le righe non selezionate in righe di contesto (` `), ma mantiene `--- /dev/null`. `git apply --reverse` fallisce perché rifiuta una patch con linee di contesto proveniente da `/dev/null`.
  3. Su file cancellati (`D`), `build_selected_patch` genera `+++ b/<path>` invece di `+++ /dev/null`.
- **Soluzione:**
  1. In `diff_view.rs`, disabilitare la selezione e i bottoni di staging parziale se lo status del file è `?`.
  2. In `build_selected_patch`, verificare se il file è una cancellazione (`+++ /dev/null`) e formattare correttamente gli header della patch per `git apply`.

### 7.2 Reset di `diff_selection` quando `is_staged` cambia
- **File:** `crates/ctrlgit-ui/src/app.rs:2646-2684` (`refresh_selected_working_diff`)
- **Problema:** Se l'utente ha righe selezionate (`diff_selection`) nel diff Unstaged e preme il tasto `+` per mettere in stage il file, `refresh_selected_working_diff` individua che il file è passato in Staged e imposta `is_staged = true`. Tuttavia, non chiama `diff_selection.clear()`, lasciando le vecchie coordinate riga/hunk evidenziate sul nuovo diff staged.
- **Soluzione:**
  Invocare `self.inspector_state.diff_selection.clear()` ogni volta che `is_staged` viene commutato automaticamente.

---

## 8. UI Inspector: Stash Untracked & File Parzialmente Staged

### 8.1 Stash Untracked in Tree View: Isolamento ID egui e Prefetch
- **File:** `crates/ctrlgit-ui/src/inspector/mod.rs:548-565` e `crates/ctrlgit-ui/src/app.rs:2281-2317`
- **Problema:**
  1. Nel rendering Tree View dei commit detail, `cached_commit_tree` e `cached_untracked_tree` sono renderizzati nello stesso container UI. Se entrambi contengono una cartella con lo stesso nome (es. `src/`), egui genera un ID collision sul widget di espansione della cartella.
  2. `prefetch_around_commit` pre-carica i diff di `detail.files` ma ignora `detail.untracked`.
- **Soluzione:**
  1. In `inspector/mod.rs:555`, racchiudere il blocco in `ui.push_id("stash_untracked_tree", |ui| { ... })`.
  2. In `prefetch_around_commit`, includere anche i file di `detail.untracked`.

### 8.2 Disambiguazione in `CommitDetail::is_untracked_file`
- **File:** `crates/ctrlgit-core/src/types.rs:347-350`
- **Problema:**
  ```rust
  pub fn is_untracked_file(&self, path: &str) -> bool {
      !self.files.iter().any(|f| f.path == path)
          && self.untracked.as_ref().is_some_and(|u| u.files.iter().any(|f| f.path == path))
  }
  ```
  Se un file tracciato è stato rimosso dall'indice (`status: D` in `files`) e contemporaneamente ricreato come untracked nello stash (`status: A` in `untracked`), `is_untracked_file` restituisce `false`. Cliccando il file nella sezione "Untracked Files", viene mostrato il diff di cancellazione invece del contenuto untracked da `^3`.
- **Soluzione:**
  Creare un'azione distinta nell'inspector `InspectorAction::SelectStashUntrackedFile(FileChange)` o passare un parametro esplicito che indichi da quale sezione proviene il click, evitando di dedurlo solo dal path.

### 8.3 Separazione Selezione Staged vs Unstaged
- **File:** `crates/ctrlgit-ui/src/inspector/mod.rs:693, 770-780, 924, 942, 1148-1158, 1270, 1289`
- **Problema:** Se un file ha modifiche sia Staged che Unstaged, cliccandolo in una sezione si accende l'evidenziazione azzurra in entrambe. Inoltre, la multi-selezione (`state.selected_files`) memorizza solo stringhe di path: selezionando il file in Unstaged, l'header di Staged mostra il bottone `Unstage (1)`.
- **Soluzione:**
  Memorizzare la sezione attiva insieme al path (es. `selected_files: HashSet<(String, bool)>` dove il booleano rappresenta `is_staged`).

### 8.4 Menu Contestuale in Commit Details e Conflicts
- **File:** `crates/ctrlgit-ui/src/inspector/mod.rs:717-760, 1512-1544` e `crates/ctrlgit-ui/src/inspector/file_tree.rs:387-439`
- **Problema:**
  In Commit Details Flat View (`commit_file_row`) e Tree View (`render_tree_node`), il tasto destro non ha alcun menu contestuale (a differenza di Multi-Commit dove c'è "Open in CtrlGit" e "Copy File Path").
  Nella lista conflitti sotto `Changes`, il tasto destro apre forzatamente l'editor conflitti anziché un menu contestuale ("Open in merge tool", "Mark resolved", "Copy File Path").
- **Soluzione:**
  Aggiungere `resp.context_menu(...)` a `commit_file_row`, `render_tree_node` e nella lista conflitti working tree.

---

## 9. Pulizia e Performance Core

- **File:** `crates/ctrlgit-core/src/repo.rs:820-881` e `crates/ctrlgit-core/src/types.rs`
- **Problema:** Ad ogni singolo refresh del repository, CtrlGit esegue comandi `git reflog` per estrarre `recent_branches` e controlla l'URL remoto per `GitHubInfo`. Nessuno di questi campi viene letto da alcuna parte nella UI.
- **Soluzione:**
  Commentare o rimuovere l'estrazione di `recent_branches` e `GitHubInfo` in `repo.rs`, e rimuovere le struct non referenziate in `types.rs` (`Search`, `PullRequest`, `BranchLog`, `Comparison`, ecc.).
