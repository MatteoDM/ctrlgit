# La rilettura dello stato su Windows: misura della fase 1 della 0.32

12/12/2026. Fase 1 del [piano della 0.32](PIANO_0_32.md): la rilettura dello stato in processo entro
1,2 × `git status` sul repository di 100 001 file (criterio 3 della 1.0). Il punto di partenza è
[`MISURA_BASE_0.31.md`](MISURA_BASE_0.31.md), sezione 3.

## 1. Il risultato

*Performance Report* in release, cinque report per lato, ognuno da un avvio dell'app; mediane di nove
letture per lettore (i testi integrali sono in [`MISURA_FASE1_0.32_dati/`](MISURA_FASE1_0.32_dati/)).

| *Status read again* | Prima (v0.31.0) | Dopo (questa fase) |
| :--- | :--- | :--- |
| Nodo Windows, Defender spento | in processo 251–257 ms, `git status` 150–155 ms: **1,64–1,71 ×, non passa** | in processo 157–175 ms, `git status` 149–152 ms: **1,04–1,16 ×, passa** |
| Nodo Linux | in processo 78–86 ms, `git status` 75–77 ms: 1,03–1,12 × | in processo 67–70 ms, `git status` 76–77 ms: **0,88–0,91 ×** |
| PC di lavoro | il report della v0.31.0 non è ancora arrivato | non misurato: pacchetto di prova pronto (sezione 5) |

Le altre righe del report non peggiorano, con un'eccezione su Windows:

| | Windows prima → dopo | Linux prima → dopo |
| :--- | :--- | :--- |
| Apertura fino al grafo disegnato | 0,33 s → 0,23–0,27 s | 0,10–0,13 s → 0,10–0,11 s |
| Refresh dopo stage e discard, letto e mostrato | 267–268 ms → 200–234 ms | 77–100 ms → 72–81 ms |
| Scorrimento, il fotogramma più lungo | grafo 5,9–25 ms, liste 5,4–6,2 ms → grafo 6,1–34 ms, liste 5,4–5,9 ms | grafo 3,5–4,5 → 3,7–4,3 ms, liste 3,4–5,7 → 3,4 ms |
| **La finestra ferma durante il refresh dopo i clic** | **4,9–9,8 ms → 5,9–14 ms** (fino a 28 ms nella versione A) | 6,3–11 ms → 6,9–11 ms |

Lo scorrimento del grafo su Windows ha un report fuori serie per lato (25 ms prima, 34 ms dopo, soglia
50 ms): il report ferma il refresh mentre scorre, quindi la lettura dello stato non gira in quel momento.

La finestra si ferma qualche millisecondo in più durante il refresh di 100 000 file (soglia 100 ms):
la ricerca occupa tutti i processori insieme al confronto dei file tracciati di gitoxide. È scritto
in `docs/ROADMAP.md` (*Media priorità*), con le due prove che lo riducono ma riportano la rilettura
oltre la soglia (sezione 4).

## 2. Dove andava il tempo

`crates/ctrlgit-core/tests/bench_status_parts.rs` (nuovo, `#[ignore]`) scompone la lettura. Mediane
di 15, prima della modifica; Windows con la configurazione dell'utente (`core.fscache=true`), e
`core.ignorecase=true` come mette `git init` su Windows:

| Parte | Nodo Windows | Nodo Linux |
| :--- | :--- | :--- |
| `inproc::status_porcelain`, la lettura del refresh | 226–233 ms | 62,2 ms |
| `git status` (configurazione dell'utente) | 125–127 ms | 65,7 ms |
| apertura e indice | 31 ms | 19,4 ms |
| HEAD contro l'indice (in parallelo al resto) | 68 ms | 45,2 ms |
| solo i file tracciati contro il disco (la cache delle cartelle di gix, `fscache`, accesa) | 79–89 ms | 54 ms |
| la stessa con `core.fscache=false` | 2 132 ms | 54 ms |
| la ricerca dei non tracciati di gitoxide, da sola | **217–226 ms** | 69–72 ms |
| `read_dir` di tutte le cartelle, un thread | 122–133 ms | 22,5 ms |
| `read_dir` di tutte le cartelle, un thread per cartella di primo livello | 23–24 ms | 5,0 ms |

- La cache delle cartelle per i file tracciati, `core.fscache`, gitoxide 0.90 ce l'ha già, ed è accesa
  su Windows: il confronto dei file tracciati non era il problema.
- Il problema era **la ricerca dei file non tracciati** (`gix_dir::walk`): legge una cartella alla
  volta, su un thread, e su Windows leggere le cartelle costa (122 ms per 100 000 voci, contro 23 ms
  su dodici thread). `git status` le legge su più thread.
- `core.ignoreCase` non c'entra: acceso o spento, la ricerca costa uguale (217 contro 220 ms).

## 3. La strada scelta

`crates/ctrlgit-core/src/git/untracked_walk.rs`: la stessa ricerca di gitoxide, su un thread per
processore (al più 16). Lo stato di gitoxide gira senza la sua ricerca (`untracked_files(None)`), e
questa gira accanto, con le opzioni, le regole di ignore, il pathspec e la tabella per le maiuscole che
lo stato le avrebbe dato.

- Ogni thread prende una cartella da una coda comune e la percorre con `gix_dir::walk` a partire da
  lì (`explicit_traversal_root`). Quando un altro thread è fermo, gli passa le cartelle tracciate che
  incontra invece di entrarci.
- Si passano solo cartelle **tracciate**, con **64 file tracciati o più**, al più **256** volte: ogni
  ricerca che parte da una sottocartella costa una dozzina di accessi al disco in più (gitoxide
  controlla i link sulla strada e se la radice è un repository), e sul PC di lavoro l'antivirus li
  rallenta.
- Si divide solo quando la ricerca non tiene niente da parte per raccogliere una cartella (non
  tracciati elencati uno a uno, ignorati non elencati), che è come lo stato li chiede: così ciò che
  esce è ciò che esce da una ricerca sola.
- Un thread che il sistema rifiuta, o una ricerca che fallisce, manda lo stato a git (`Err`), come ogni
  lettura in processo che non sa rispondere come git.

Le alternative scartate:
- **`status_choice` che cronometra i due lettori anche senza sparse index** (l'esempio del piano):
  avrebbe usato `git status` su Windows, cioè un processo a ogni refresh (100 ms–1 s sotto un
  antivirus aziendale), e il report confronta proprio il lettore in processo. Non serve più: il
  lettore in processo ora è veloce quanto git.
- **Un lettore delle cartelle scritto da noi** (regole di ignore, repository annidati, sparse): rifare
  `gix_dir` con il rischio di elencare altro da git. La strada scelta riusa `gix_dir` com'è.

## 4. Le varianti misurate sul nodo Windows

Tutte con lo stesso algoritmo; cambia quanti thread cercano e con che priorità. Report integrali nella
cartella dei dati (`report-windows-variante-*`).

| Variante | Rapporto | La finestra ferma durante il refresh |
| :--- | :--- | :--- |
| A: un thread per processore (12), senza soglia di 64 file | 0,98–1,07 × (5 report) | 6,1–28 ms |
| B: metà dei processori (6) | 1,12 × (1 report) | 11 ms |
| C: due terzi (8) | 1,10–1,19 × (2 report) | 9,8–13 ms |
| D: 12 thread a priorità *below normal* | 1,10–1,23 × (5 report, uno **non passa**) | 7,2–12 ms |
| **Scelta**: 12 thread, priorità normale, soglia di 64 file | **1,04–1,16 ×** (5 report) | 5,9–14 ms |

- Fra A e la scelta la soglia di 64 file non pesa: un confronto alternato sullo stesso binario
  (`bench_status_parts`, tre giri per lato) dà 137–153 ms senza soglia e 138–146 ms con. Le serie di
  report fatte in momenti diversi variano di ±10 ms.
- La priorità più bassa protegge la finestra, ma sotto carico i thread della ricerca cedono la CPU
  anche al confronto dei file tracciati di gitoxide, e la rilettura esce dalla soglia.

## 5. Il PC di lavoro

Il "prima" (*Performance Report* della v0.31.0 lanciato al lavoro) è chiesto a Matteo. Per il "dopo"
c'è un pacchetto di prova costruito sul nodo Windows da questo ramo (`win.sh package --dry-run`,
`dist\dry-run\` del nodo). Finché il "dopo" non arriva, la voce di roadmap resta aperta solo per
quella misura.

## 6. Le macchine e il carico

Come in [`MISURA_BASE_0.31.md`](MISURA_BASE_0.31.md), sezione 2: nodo Windows (i5-10400T, 12 thread,
Git for Windows 2.56.1 con `core.fscache=true`, protezione in tempo reale di Defender spenta, finestra
vera massimizzata, nessun container né build durante i report); nodo Linux (i5-8400, 6 thread, git
2.56.0, Xvfb e disegno software; carico all'inizio dei report da 4,0 a 0,5). Repository:
`scripts/bench_repos.py files`, stesso `HEAD` sui due nodi (`f6d91e97`), 22 modifiche.

## 7. La correttezza

- `tests/inproc_vs_cli.rs::repo_refresh__untracked_files_walked_on_several_threads_are_the_ones_git_lists`:
  un albero largo (24 cartelle da 75 file tracciati) con non tracciati a ogni profondità, `.gitignore`
  nelle sottocartelle con negazione, una cartella ignorata dentro una tracciata, `info/exclude`, un
  repository annidato, cartelle vuote, una cartella tracciata svuotata; otto letture, ognuna uguale a
  `git status`. Le cartelle passate ad altri thread sono state contate a mano (da 28 a 42 per lettura).
- La contro-revisione (un sub-agente indipendente) ha confrontato la ricerca su più thread con quella
  di gitoxide su un thread, 10 volte normali e 10 forzando il passaggio di ogni cartella tracciata, e lo
  stato con `git status` 30 volte per fixture: link simbolici, fifo, repository annidati anche bare, file
  `.git`, catene di 30 livelli, gitlink, `core.ignoreCase` con cartelle rinominate, worktree collegati,
  sparse checkout cone e non cone, *assume-unchanged*. Tutto uguale. Ha trovato un blocco confermato (un
  thread rifiutato dal sistema lasciava gli altri in attesa per sempre) e tre punti plausibili (percorsi
  Windows oltre 260 caratteri, costo di ogni ricerca da una sottocartella, thread che non si fermavano
  dopo un errore): tutti corretti prima delle misure finali.
