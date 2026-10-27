# Audit dell'interfaccia del codice: diff, file e cronologia

Richieste del 2026-10-27, dopo `docs/GIT_SEMANTICS_AUDIT.md` (che riguarda cosa fa git; questo
documento riguarda come si legge e si modifica il codice in CtrlGit). Il riferimento è quello
indicato dall'utente: VS Code per il diff, GitKraken per il resto.

Ogni voce dice cosa succedeva, cosa ci si aspetta, cosa è stato fatto e quale test lo protegge.

## Stato

| # | Richiesta | Stato | Test |
|---|---|---|---|
| 1 | La sidebar sinistra si nasconde quando un file occupa il centro, e torna col grafo | **Fatto** | `e2e_the_sidebar_steps_aside_while_a_diff_is_open` |
| 2 | Diff come VS Code: righe allineate dentro un blocco modificato, nessuno spazio tra le evidenziazioni | **Fatto** | `a_line_inserted_inside_a_modified_block_takes_its_own_row`, `unrelated_lines_and_long_blocks_go_side_by_side_in_order` (`inline_diff.rs`), `side_by_side_lines_up_a_modified_block_as_vs_code_does`, `changed_rows_and_their_highlights_join_without_a_gap` (`diff_view.rs`) |
| 3 | La riga in vista resta la stessa dopo resize, a capo, file intero | **Fatto** | `the_line_at_the_top_stays_there_when_the_layout_changes` (`diff_view.rs`), `e2e_the_diff_keeps_its_line_through_resizes_wrap_and_the_whole_file` |
| 4 | Evidenziazione della sintassi e completamento di base | Da fare | |
| 5 | Dal diff, il file intero modificabile come in un editor | Da fare | |
| 6 | Cronologia del file accanto al blame | Da fare | |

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
   riga e sono squadrate, come in VS Code. Tolto il mezzo pixel aggiunto in fondo alle righe per
   coprire le fughe.

Non fatto: VS Code ricalcola anche il diff *per righe* con il suo algoritmo; CtrlGit usa quello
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
