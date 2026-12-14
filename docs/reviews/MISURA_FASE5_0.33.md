# Le misure della fase 5 della 0.33

14/12/2026. Fase 5 del [piano della 0.33](PIANO_0_33.md): le tre misure che la 0.32 ha lasciato in
roadmap, sul nodo Windows, e quella del minore 15 della [revisione mirata della
0.32](REVISIONE_MIRATA_0.32.md). I testi integrali sono in [`MISURA_FASE5_0.33_dati/`](MISURA_FASE5_0.33_dati/).

Le macchine e il repository sono quelli di [`MISURA_BASE_0.31.md`](MISURA_BASE_0.31.md), sezione 2: nodo
Windows (i5-10400T, 12 thread, Git for Windows 2.56.1 con `core.fscache=true`, protezione in tempo reale di
Defender spenta, finestra vera a 1920×1080 massimizzata), `target\bench\files100k` (100 001 file, 22
modifiche), nessuna suite, build o container durante le misure (CPU al 2 % prima). Nodo Linux (i5-8400, 6
thread, git 2.56.0), carico 3,5–4,7 durante la misura dei sottomoduli (altre sessioni ferme, solo I/O di
btrfs).

Prima delle misure sul nodo Windows restavano 1,9 GB liberi su C:: sono state tolte le uscite di build di
`ctrlgit-core`, `ctrlgit-ui` e `ctrlgit` in `target\debug\build\` che nessuna build toccava da più di tre
giorni (548 cartelle, circa 42 GB; la build calda resta). Dopo: 47 GB liberi.

## 1. La lettura in processo dello stato: 0.31.0 contro 0.30.1

La voce di roadmap: *Performance Report*, 225–230 ms con la 0.30.1, 251–257 ms con la 0.31.0, stesso
`git status`. Qui lo stesso test di misura (`bench_m5_status`, non nel repository: `status_porcelain` e
`git status` come li lancia CtrlGit, mediane di 15 dopo una lettura a vuoto, configurazione dell'utente)
copiato nei sorgenti dei due tag e di questo ramo, costruito con ogni funzione su un confine di 64 byte
(`-C llvm-args=-align-all-functions=6`, controllato nell'impronta di cargo), cinque giri alternati:

| | in processo | `git status` | rapporto |
| :--- | :--- | :--- | :--- |
| v0.30.1 | 230,8–234,9 ms | 122,1–123,0 ms | 1,88–1,92 × |
| v0.31.0 | 235,4–237,8 ms | 122,3–123,3 ms | 1,92–1,94 × |
| questo ramo (fase 5 della 0.33) | 136,3–150,1 ms | 122,0–123,0 ms | 1,11–1,23 × |

**I 25 ms erano disposizione del codice.** Allineati, la 0.31.0 legge 2–6 ms (1–3 %) più della 0.30.1, non
25: dentro ciò che l'allineamento non toglie (la libreria standard non si allinea), o un costo piccolo del
codice della 0.31 (per esempio i file di configurazione inclusi, minore 3 della revisione della 0.30.1), non
cercato oltre. La voce si chiude.

Nello stesso confronto questo ramo dà 1,11–1,23 × `git status`: senza la finestra e senza il resto
dell'app il `git status` del nodo è più veloce (122 ms contro i 145–150 dei report), e il rapporto più
alto. Il criterio 3 si misura con il *Performance Report*, che dà 1,06–1,14 × (sezione 2).

## 2. La finestra ferma durante il refresh di 100 000 file

*Performance Report* in release, cinque report per variante, ognuno da un avvio dell'app. La riga è *the
refresh after them*, la soglia 100 ms; prima della 0.32 (v0.31.0) 4,9–9,8 ms, con la 0.32 5,9–14 ms.

| Variante | La finestra ferma | *Status read again* |
| :--- | :--- | :--- |
| Questo ramo, com'è | 5,7 / 7,3 / 17 / 26 / 14 ms | 1,06–1,14 × |
| A: il confronto dei file tracciati di gix su 6 thread invece di 12 (`thread_limit`), sei report | 16 / 22 / 31 / 9,2 / 7,4 / 9,7 ms | 0,91–1,03 × |
| C: il thread della finestra a priorità *above normal* (solo Windows) | 7,0 / 6,1 / 5,0 / 5,0 / 18 ms | 1,04–1,17 × |
| D: A e C insieme | 25 / 6,9 / 4,5 / 6,8 / 5,4 ms | 0,92–0,99 × |

- Meno thread al confronto di gix rendono la rilettura più veloce (la ricerca dei non tracciati e il
  confronto non si contendono più dodici processori), ma non proteggono la finestra.
- La priorità più alta del thread della finestra la protegge quasi sempre, non sempre (un report su
  cinque, 18 e 25 ms).
- **Matteo ha scelto di lasciare com'è** (14/12/2026): nessuna variante entra. La voce di roadmap resta,
  con questi numeri. Le varianti sono state provate con una manopola temporanea letta da un file accanto
  all'eseguibile, tolta prima del commit.

## 3. Hard Reset: ciò che resta del costo del guard

`bench_hard_reset` su `reset100k` (lo stato della revisione del 06/12: 20 file modificati di cui 5 in
stage, 10 non tracciati, reset al commit prima), cinque esecuzioni, mediane; `bench_cancel_diff_lock` su
`lock100k`; `git status` sullo stesso albero toccato (`GIT_OPTIONAL_LOCKS=0`, come lo lancia CtrlGit).

| | Fase 3 della 0.31 (08/12) | Questo ramo |
| :--- | :--- | :--- |
| Lettura per la domanda (su un thread) | 193 ms (massimo 279), 4 processi | **191 ms** (massimo 255), 4 processi |
| I quattro `git diff` del guard, ciascuno | 110–157 ms | 105–157 ms |
| Esecuzione (il guard di nuovo, poi `git reset --hard`) | 3 669 ms, di cui il reset 3 490 | 5 722 ms, di cui il reset 5 576 |
| Toccare 100 001 file | 12,9 s | 17,6 s |
| Prima lettura del guard di un albero toccato | 31,8 s | **65,6 s** |
| La stessa, indice rinfrescato | 223 ms | 217 ms |
| `git status` dell'albero toccato | 6,1 s | 5,9 s |

- **Il guard costa quanto prima**: circa 0,15–0,2 s per lettura, quattro processi. Il `git reset --hard` da
  solo è passato da 3,5 a 5,6 s, e toccare i file da 12,9 a 17,6 s: con ogni probabilità il disco del nodo
  (il reset è tutto di git, e git non è cambiato), che era quasi pieno fino a prima della misura; non
  verificato. Il confronto con la v0.28.0 della voce non
  è rifatto.
- **L'albero toccato: trovata la causa** (`albero-toccato-scomposto-windows.txt`). Un solo `git diff --raw
  HEAD -- .` su 100 000 file toccati dura 28,0 s; `git update-index -q --refresh` 6,0 s (git li rilegge su
  più thread, come `git status`, 6,2 s); dopo il refresh lo stesso `git diff` dura 0,1 s. Il guard lancia
  in parallelo due `git diff` del disco, che rileggono ciascuno ogni file su un thread solo e poi
  rinfrescano l'indice sotto il lock: 65,6 s, 11 volte `git status`.
- **Non corretto qui**: rinfrescare l'indice prima (`git update-index -q --refresh`, poi i `git diff`)
  porterebbe la prima lettura a circa 6 s, ma aggiunge a ogni Hard Reset un processo git che scrive l'indice
  (100 ms–1 s sotto un antivirus aziendale, e `index.lock` da gestire al *Cancel*), anche quando l'albero
  non è toccato: peggiora il caso normale (regola 0 della skill `performance`). La strada va decisa nella
  voce di roadmap, con questi numeri.
- **La misura con Defender acceso** resta da fare: cambiare Defender sul nodo è di Matteo.

## 4. Il minore 15: molti sottomoduli piccoli

`bench_submodules` (release, non allineato), un genitore con 60 sottomoduli da 10 file, il tick a riposo
che legge i sottomoduli (mediana di 15), tre giri alternati sul nodo Linux:

| | Il tick che legge i sottomoduli | Fra due letture |
| :--- | :--- | :--- |
| v0.31.0 | 47,2–49,2 ms | 16,0–17,0 ms |
| v0.32.0 | 65,9–69,1 ms | 21,7–22,4 ms |
| questo ramo | 48,9–50,7 ms | 16,5–17,1 ms |

Con un indice senza una cartella da dividere la ricerca dei non tracciati non parte più thread: il tick
torna ai numeri della 0.31.0. Su `files100k` la ricerca su più thread resta (sezioni 1 e 2).
