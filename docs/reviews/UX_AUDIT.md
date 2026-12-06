# Audit dell'interfaccia del codice: diff, file e cronologia

Richieste del 2026-10-27, dopo `docs/reviews/GIT_SEMANTICS_AUDIT.md` (che riguarda cosa fa git; questo
documento riguarda come si legge e si modifica il codice in CtrlGit). Il riferimento è quello
indicato dall'utente: Client K per il diff, Client A per il resto.

Ogni voce dice cosa succedeva, cosa ci si aspetta, cosa è stato fatto e quale test lo protegge.

## Stato

| # | Richiesta | Stato | Test |
|---|---|---|---|
| 1 | La sidebar sinistra si nasconde quando un file occupa il centro, e torna col grafo | **Fatto** | `e2e_the_sidebar_steps_aside_while_a_diff_is_open` |
| 2 | Diff come Client K: righe allineate dentro un blocco modificato, nessuno spazio tra le evidenziazioni | **Fatto** | `a_line_inserted_inside_a_modified_block_takes_its_own_row`, `unrelated_lines_and_long_blocks_go_side_by_side_in_order` (`inline_diff.rs`), `side_by_side_lines_up_the_lines_of_a_modified_block`, `changed_rows_and_their_highlights_join_without_a_gap` (`diff_view.rs`) |
| 3 | La riga in vista resta la stessa dopo resize, a capo, file intero | **Fatto** | `the_line_at_the_top_stays_there_when_the_layout_changes` (`diff_view.rs`), `e2e_the_diff_keeps_its_line_through_resizes_wrap_and_the_whole_file` |
| 4 | Evidenziazione della sintassi e completamento di base | **Fatto** (colori ~200 linguaggi; completamento per parole, senza language server) | `common_languages_are_recognised_and_coloured`, `a_new_hunk_starts_the_grammar_over_and_streams_are_separate`, `ranges_follow_expanded_tabs` (`syntax.rs`), `the_code_of_a_diff_takes_its_syntax_colours_once_highlighted` (`diff_view.rs`), `completion_offers_the_words_of_the_file` (`code_editor.rs`) |
| 5 | Dal diff, il file intero modificabile come in un editor | **Fatto** | `enter_keeps_the_indentation_and_opens_a_block`, `brackets_close_themselves_and_are_stepped_over`, `tab_and_shift_tab_indent_and_outdent_the_selected_lines`, `line_endings_and_indentation_follow_the_file`, `a_line_keeps_its_colours_while_an_edit_above_moves_it` (`code_editor.rs`), `e2e_the_file_of_a_diff_is_edited_completed_and_saved`, `e2e_the_file_of_a_commit_is_shown_as_committed` |
| 6 | Cronologia del file accanto al blame | **Fatto** | `file_history_follows_the_file_across_a_rename` (`tests/ops_workflows_e2e.rs`), `e2e_the_history_of_a_file_lists_its_commits_and_their_diffs`, `e2e_the_file_view_has_the_history_too` |

---

## 1. Sidebar nascosta mentre un file occupa il centro

**Prima**: aprendo il diff di un file la sidebar sinistra (branch, remoti, tag) restava aperta e
toglieva spazio al codice. Il merge editor già la nascondeva (`ctrlgit.conflicts.hideSidebar`).

**Ora**: con il diff, il file o la sua cronologia al centro la sidebar si nasconde; torna quando
si torna al grafo (`Esc`, *Graph*, il tasto indietro del mouse). Nuova impostazione
`ctrlgit.diff.hideSidebar` (default accesa, *Settings → Appearance → Hide Left Sidebar in File
Views*). `Ctrl+Shift+B` la mostra o la nasconde per il file aperto senza cambiare
l'impostazione (`code_sidebar_override`, azzerato quando il file si chiude).

## 2. Diff: allineamento e righe senza spazi

**Prima**, due problemi:

1. *Side by side*, dentro un blocco di righe tolte seguite da righe aggiunte la riga *k* di
   sinistra andava accanto alla riga *k* di destra. Se il blocco aveva una riga inserita in
   mezzo (un commento, un parametro su una riga nuova), tutte le righe dopo scivolavano di una:
   righe quasi uguali finivano su righe diverse e il blocco sembrava cambiato tutto.
2. Le evidenziazioni delle parole cambiate erano alte una riga meno 2 px, con gli angoli
   arrotondati, e gli sfondi delle righe avevano il bordo sfumato con cui egui disegna ogni
   forma: tra due righe cambiate consecutive restava una linea più chiara.

**Ora**:

1. `inline_diff::inline_block_diff` restituisce, oltre alle parti cambiate, come si allineano i
   due lati: il porting di `computeRangeAlignment` (`diffEditorViewZones.ts` di VS Code). Una
   modifica con testo tenuto prima, su entrambi i lati, fa iniziare la sua riga accanto alla
   corrispondente; una modifica con testo tenuto dopo, sul lato tolto, fa lo stesso con la riga
   dove finisce. Fra due punti di allineamento le righe vanno in ordine e il lato più corto
   riceve righe vuote in fondo. Il layout side-by-side (`DiffLayout::build_from`) confronta i
   blocchi mentre si costruisce, fino a 400 000 caratteri per diff (`ALIGN_BUDGET_CHARS`; oltre,
   i blocchi restano in ordine, così un diff enorme si apre subito), e tiene le parti cambiate
   trovate per disegnarle. Un nuovo layout dello stesso testo (altra larghezza con l'a capo,
   l'altra modalità) riusa confronti e allineamenti invece di rifarli.
2. `code_view::fill_crisp`: sfondi, evidenziazioni e strisce sono rettangoli allineati ai pixel e
   senza sfumatura (una mesh di un colore); le evidenziazioni prendono tutta l'altezza della
   riga e sono squadrate, come in Client K. Tolto il mezzo pixel aggiunto in fondo alle righe per
   coprire le fughe.

Non fatto: Client K ricalcola anche il diff *per righe* con il suo algoritmo; CtrlGit usa quello
di git (configurabile con `diff.algorithm`), e allinea dentro i blocchi che git produce.

## 3. La riga in vista resta quella

**Prima**: la posizione del diff era un offset in punti. Con l'a capo attivo un resize della
finestra, attivare o togliere l'a capo, *Show Full File*, mostrare gli spazi o passare
all'altra modalità cambiavano l'altezza delle righe sopra, e la vista finiva altrove.

**Ora**: `DiffSelectionState` tiene un'ancora (`ScrollAnchor`): la riga in cima alla vista per
numero (nel file nuovo, o nel vecchio per una riga tolta) e quanto ne è già passato. Quando il
layout cambia la vista torna su quella riga, o sulla prima dopo se il nuovo diff non la mostra.
Vale anche per un diff ricaricato dopo lo stage di alcune righe. La vista del file ha lo stesso
meccanismo per riga. Trovato con il test: lo scroll di egui faceva "rimbalzare" un offset oltre
la fine del contenuto del frame prima (il layout a capo è più alto) e lo riportava indietro per
inerzia; nelle viste di codice il rimbalzo è spento (`kinetic.rubber_band = false`).

## 4. Evidenziazione della sintassi e "intellisense di base"

**Prima**: nessun colore nel codice (`syntect` era stato tolto come dipendenza non usata).

**Ora** (`syntax.rs`): le grammatiche di Sublime Text e quelle aggiuntive di `bat` (`two-face`,
circa 200 linguaggi: Rust, TypeScript/TSX, Python, Go, Java, Kotlin, Swift, C/C++, C#, PHP, Ruby,
shell, HTML, CSS/SCSS, JSON, YAML, TOML, Markdown, SQL, Dockerfile, Makefile, CMake, Vue,
Svelte, Zig, Dart…), con il motore regex in Rust puro (nessuna libreria C da compilare su
Windows e macOS). Il riconoscimento usa nome, estensione o la riga `#!`. Un tema interno
traduce gli scope in categorie di token, dipinte con i colori Dark+ o Light+ di VS Code secondo
il tema. Il lavoro gira su un thread, l'ultima richiesta per prima, e si interrompe se nessuno
vuole più il risultato (trovato dai test sotto carico: un diff enorme abbandonato teneva
occupato il worker). Nei diff il lato vecchio e quello nuovo sono due flussi, ripartiti a ogni
hunk; le righe di contesto alimentano entrambi. Righe oltre 4 000 caratteri restano senza colori.

"Intellisense" nel senso di Client K con un'estensione di linguaggio (tipi, definizioni, errori)
richiede un language server per linguaggio: fuori dallo scopo di un client git. Quello che Client K
fa senza estensioni c'è, nell'editor del punto 5: completamento con le parole del file
(`editor.wordBasedSuggestions`), indentazione automatica, parentesi chiuse da sole.

## 5. Il file intero, modificabile

**Prima**: dal diff si vedevano solo le modifiche; il file intero solo dalla scheda *Files*, in
sola lettura.

**Ora**: il pulsante **File** nell'header del diff mostra il file. Se il diff è del working tree,
il file su disco in un editor (`code_editor.rs`): numeri di riga, colori, `Ctrl+S` salva
mantenendo `\r\n` o `\n`, `Ctrl+Z` della digitazione, Invio che mantiene l'indentazione (un
livello in più dopo `{ [ ( :`), Tab con quello che il file usa, Tab/Shift+Tab su una selezione,
parentesi chiuse da sole, completamento con le parole del file. Le modifiche non salvate restano
per percorso mentre si guardano altri file (*Editing ●*), e uscire dal repository o dall'app
lo chiede prima. Dopo il salvataggio il diff si aggiorna. Per un commit il file è quello del
commit, in sola lettura (`ops::file_at_revision`). `Esc` mentre si scrive esce dal testo e non
chiude il diff (prima la gestione globale di `Esc` e `Alt+←` lo chiudeva).

## 6. Cronologia del file

**Ora**: **File History** accanto al Blame, nel diff e nella vista file: i commit che hanno
toccato il file (`git log --follow -M`, percorsi letterali: `[` e `*` nei nomi non sono pattern),
con autore, data, hash e l'eventuale rinomina; a destra il diff del file nel commit scelto, con
il nome che il file aveva allora. `↑`/`↓` scorrono i commit, il doppio clic mostra il commit nel
grafo. Al massimo 2 000 commit.

Trovato col test: il corpo della cronologia nella vista file era posato sull'intero riquadro,
header compreso, e le righe dell'elenco coprivano il pulsante per chiuderla.

---

# Seconda tornata: selezione, dimensioni, Compare, backend, prestazioni

Richieste del 2026-10-27, dopo i punti sopra.

| # | Richiesta | Stato | Test |
|---|---|---|---|
| 7 | Side by side, la selezione (mouse, tastiera, Ctrl+click) si vede anche sul lato opposto | **Fatto** | `side_by_side_the_rows_selected_on_one_side_are_marked_on_the_other` (`diff_view.rs`) |
| 8 | Dimensione del testo dell'interfaccia separata da quella dell'editor | **Fatto** | `e2e_the_interface_font_size_is_set_apart_from_the_code`, `older_config_files_get_the_readable_default_zoom` (`config.rs`) |
| 9 | Compare come il diff: overview ruler a tre corsie, a capo | **Fatto** | `e2e_compare_has_the_overview_ruler_and_word_wrap_of_the_diff_view` |
| 10 | Backend gix + git con un git personalizzato usava solo git | **Fatto** | `a_chosen_git_with_another_system_configuration_is_read_in_process_with_it` (`tests/inproc_setting.rs`) |
| 11 | Calo di prestazioni | **Fatto** (causa trovata: l'allineamento side by side sul thread della UI) | `a_diff_too_long_to_line_up_at_once_is_lined_up_in_the_background` (`diff_view.rs`), `bench_code_diff` |

## 7. Selezione speculare

**Prima**: side by side, selezionando righe su un lato l'altro lato segnava solo il gutter (e
solo in un diff del working tree); il cursore incorniciava la riga di un lato solo.

**Ora**: le righe che la selezione copre su un lato (stessa regola dello stage: una selezione
che finisce all'inizio di una riga non la prende) sono evidenziate anche sull'altro, comprese le
righe vuote di allineamento; il cursore incornicia la riga su entrambi i lati. Vale per mouse,
clic sui numeri di riga, `Shift`+frecce e `Ctrl`+clic, in ogni diff. (Il diff editor di Client K
non lo fa: lo fanno i client git che lavorano per righe, ed è ciò che lo stage prende.)

## 8. Dimensione del testo dell'interfaccia

**Prima**: c'era solo lo zoom, che scala tutto insieme, e la dimensione del codice; il testo di
toolbar, liste e pannelli non si poteva bilanciare con quello del diff.

**Ora**: *Settings → Appearance → Interface Font Size* (`ctrlgit.ui.fontSize`, 10–18 px,
default 13): titoli, testo piccolo e gli stili di testo di egui mantengono le proporzioni; il
codice resta su *Editor → Font size*. I pulsanti della toolbar crescono col testo.

## 9. Compare allineato al diff

**Prima**: lo stream del Compare aveva la scrollbar di egui, senza l'overview ruler del diff
(corsia di selezione/ricerca, righe tolte, righe aggiunte) e senza a capo.

**Ora**: a destra dello stream il ruler del diff, con le righe tolte e aggiunte di tutti i file
disegnati finora alla loro posizione nello stream; clic o trascinamento scorrono lì. Il pulsante
*Word Wrap* (`Alt+Z`, la stessa impostazione del diff) manda a capo anche nel Compare, unificato
e side by side; senza a capo, in unificato, una slide bar sotto lo stream. Restano senza: la
selezione del testo e `Ctrl+F` nello stream (il diff di un file li ha).

## 10. Git personalizzato e reader in-process

**Prima**: con un git scelto in *Git executable* che legge altri file di configurazione di
sistema (un'altra installazione), il reader gix rinunciava e ogni lettura passava a git, in
contrasto con *Read backend*.

**Ora**: il reader chiede a quel git i suoi file di sistema (`git config --show-scope`, una
volta per scelta) e apre il repository con quelli (`open_with_system_files`): letture in
process, con la stessa configurazione di git (il test confronta l'output con quello di git). Solo
se quel git ne legge più di due il reader rinuncia, come prima.

## 11. Prestazioni

Misurato (release, benchmark esistenti e un nuovo `bench_code_diff` su codice Rust con i colori
della sintassi): nessun repaint continuo, frame inattivi e di scroll sotto i 2 ms come nella
0.8.0. Il costo nuovo era l'allineamento VS Code del punto 2: confrontava tutti i blocchi
modificati (fino a 400 000 caratteri, ~10 ms per un blocco riscritto di 16 000) sul thread della
UI, all'apertura del diff e per ogni file che entra in vista nel Compare. Ora sul thread della UI
si confrontano al massimo 12 000 caratteri; il resto lo allinea un worker in background e il
layout si ricostruisce tenendo ferma la riga in vista. Clic su un file fino al diff, side by side,
peggiore: 44 ms → 10 ms; primo frame: 40 ms → 4.6 ms.

Costi rimasti: i colori della sintassi (syntect con il motore regex in Rust puro) costano circa
0.9 s di CPU ogni 10 000 righe, su un thread in background; l'heap dopo il Compare include le
grammature caricate (~5 MB).

