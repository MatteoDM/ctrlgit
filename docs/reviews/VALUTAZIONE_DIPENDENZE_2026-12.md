# Valutazione degli aggiornamenti di Dependabot, 21/12/2026

Che cosa prendere delle quattro pull request aperte di Dependabot (#18, #12, #11, #10), quando e come. Ogni
aggiornamento è stato provato su un ramo locale preso da `main` (`86049f5b`, dopo la 0.34.0), non sul ramo di
Dependabot. Nel frattempo `main` è avanzato di un commit (`7de190cb`, solo `scripts/package.sh` e la roadmap):
non cambia nulla qui. Nessuna PR è stata unita, chiusa o commentata, e niente è stato inviato a GitHub.

## Riassunto

| Aggiornamento | Codice da cambiare | Linux | Windows | Proposta |
| :--- | :--- | :--- | :--- | :--- |
| **Ramo minimo**: 8 crate, quelli che servono a *Dependencies* (7 sono in #18) | nessuno | 3648 / 0 | 3532 / 0 | **0.34.1** |
| **#18** intera, più `pin-project-lite` | nessuno | 3648 / 0 | 3532 / 0 | il resto nella **0.35** |
| **#12** `notify` 9 | nessuno | 1 fallito al primo giro, non riprodotto | 3532 / 0 | **0.35**, alla 9.0.1 |
| **#11** `gix` 0.91 | 2 file, una ventina di righe | 3648 / 0 | 3532 / 0 | **0.35**, per prima |
| **#10** `merman` 0.11 | nessuno | 3648 / 0 | non provato | **saltata**: meglio la 0.13.1 |
| `merman` 0.13.1, al posto di #10 | 1 riga di `Cargo.toml` (due feature) | 3648 / 0 | non provato | **0.35**, in fondo |

Le colonne delle suite dicono superati / falliti. Clippy con `-D warnings` è pulito su tutti i rami (Linux);
per #18, #12 e #11 anche con i target Windows e macOS. macOS non ha eseguito test: serve un giro di CI.

Tre cose trovate per strada:

1. **#18 da sola non fa tornare verde *Dependencies***: lascia `pin-project-lite` 0.2.17, ritirato da crates.io.
2. **La 0.34.0 ha un difetto che `gix` 0.91 corregge**: con `working-tree-encoding=UTF-16` nei `.gitattributes`, un
   file non toccato può risultare modificato, probabilmente a ogni checkout su Windows (sezione #11).
3. **Il rosso su Windows non è il test di *Drop Stashes***: è un altro test instabile, che fallisce anche senza
   aggiornamenti (sezione *Il test rosso su Windows*).

## Lo stato di *Dependencies* su `main`

Riprodotto in locale con `cargo-deny` 0.22.3: quattro avvisi e cinque crate ritirati (*yanked*); licenze, divieti e
sorgenti sono a posto. Nessuno dei quattro avvisi tocca CtrlGit:

| Avviso | Crate | Perché non ci tocca |
| :--- | :--- | :--- |
| RUSTSEC-2026-0649 | `serde_json` 1.0.154 | riguarda `RawValue`: la feature `raw_value` non è attiva in nessun punto dell'albero (`cargo tree -e features`) |
| RUSTSEC-2026-0650 | `serde_json` 1.0.154 | l'esaurimento dello stack passa dallo stesso `RawValue` |
| RUSTSEC-2026-0659 | `serde_json` 1.0.154 | serve una mappa con chiavi `bool` letta da JSON: nel nostro codice non ce n'è nessuna (le dipendenze non sono state controllate) |
| RUSTSEC-2026-0620 | `curve25519-dalek` 5.0.0 | solo con il backend AVX-512, che si attiva compilando con `avx512ifma` e `avx512vl`, `target-cpu=native` o `--cfg curve25519_dalek_backend="avx512"`: nessuno script o workflow lo fa |

I ritirati sono `serde`, `serde_core`, `serde_derive` 1.0.229, `owned_ttf_parser` 0.25.1 e `pin-project-lite` 0.2.17.
Un crate ritirato continua a compilare: il rosso è un segnale da chiudere, non un guasto della 0.34.0.

## Il test rosso su Windows

In #18 e #12 l'unico test fallito è `e2e_a_repository_that_no_longer_exists_is_forgotten`, non quello corretto da
`30c0d3a6`:

```
panicked at crates\ctrlgit-ui\src\app\e2e_tests\repos.rs:458:42:
Os { code: 32, message: "The process cannot access the file because it is being used by another process." }
```

Il test cancella la cartella del repository aperto (`fs::remove_dir_all(&current)`) mentre qualcosa la tiene ancora in
uso. Fallisce allo stesso modo sul ramo della fase 8 della 0.34 (`ff0c717f`, run `50594138667`), senza aggiornamenti di
dipendenze. Sul nodo Windows è passato con il ramo minimo e con #18.

**Causa, provata dopo.** Il controllo delle firme delle righe del grafo è un `git log --format=%H%x1f%G?` avviato su un
thread con la cartella del repository come cartella di lavoro, e su Windows una cartella in cui gira un processo non si
cancella. Il test non lo aspettava. Sul nodo il controllo si legge in process e `git` non parte; con
`CTRLGIT_NO_INPROC=1` il test fallisce 8 volte su 8 con lo stesso errore della CI.

**Correzione (deciso da Matteo: nella 0.34.1).** Solo nei test: `Driver::settle` aspetta anche il controllo delle
firme, e il test, prima di cancellare la cartella, aspetta che non giri né quello né un refresh periodico. Con
`CTRLGIT_NO_INPROC=1` passa 12 volte su 12 sul nodo Windows (10 su 10 la prima versione, senza il refresh); suite complete verdi, Linux 3648 / 0 e Windows 3532 / 0,
clippy pulito.

Resta da capire perché sul runner di GitHub il controllo delle firme sia passato a `git` invece di leggersi in process:
se succede anche sui Windows degli utenti, è un processo in più a ogni pagina del grafo.

## #18, gruppo *compatible* (11 aggiornamenti)

**Che cosa cambia.** Quasi tutto è manutenzione. Tre crate cambiano qualcosa per l'utente:

- **`trash` 5.4.0 → 5.4.2**. Su Windows, prima un file su un disco di rete veniva cancellato per sempre senza dirlo, e
  uno troppo grande per il Cestino apriva una finestra di conferma che bloccava l'operazione; ora ogni file passa da
  `RecycleItem`, che in quei casi lo lascia dov'è e dà errore. È meglio, e CtrlGit controlla già quei casi prima
  (`trash.rs`, `why_the_bin_would_not_keep_them`). Ma:
  - i file si spostano **uno alla volta** invece che in una sola operazione: con migliaia di file il costo non è
    misurato;
  - su Windows un solo percorso ambiguo (punto o spazio finale, o un nome riservato come `aux.txt`) fa fallire tutta
    l'operazione prima che si sposti qualcosa;
  - su Linux un link simbolico su un altro filesystem non va più nel cestino, resta dov'è;
  - la 5.4.2 si dichiara l'**ultima versione: il crate non è più mantenuto**. Non c'è ancora un avviso RUSTSEC; se
    arriva, *Dependencies* torna rossa, perché `trash` è una dipendenza diretta.
- **`ssh-key` 0.7.0-rc.12 → 0.7.0**: finalmente la versione stabile. Le chiavi nuove con passphrase usano 32 giri di
  bcrypt invece di 16: più robuste, un po' più lente da creare e aprire. #18 fissa la 0.7.0; il 19/12 è uscita la
  0.7.1.
- **`two-face` 0.5.3**: le grammatiche di `bat` 0.27; può cambiare qualche colore nei diff.

Dipendenze: 732 voci in `Cargo.lock` (erano 720), 4 crate compilati in più. `ml-dsa` e gli altri della crittografia
post-quantistica compaiono nel lock ma non vengono compilati. Licenze: tutte già ammesse da `deny.toml`.

**Perché la CI è rossa.** `cargo deny (advisories)`: `detected yanked crate (try cargo update -p pin-project-lite)`,
l'unico errore rimasto. `Test (windows-latest)`: il test instabile qui sopra.

**Che cosa costa.** Nessuna modifica al codice. Con `pin-project-lite` 0.2.19 in più, *Dependencies* è verde.

### Il ramo minimo

Solo ciò che `cargo deny` segnala, tutto in `Cargo.lock`: `serde`, `serde_core`, `serde_derive` 1.0.230, `serde_json`
1.0.157, `curve25519-dalek` 5.1.0, `owned_ttf_parser` 0.25.3, `pin-project-lite` 0.2.19, e `ab_glyph` 0.2.33.

`ab_glyph` non è segnalato ma è obbligatorio: seguendo solo i suggerimenti di `cargo deny`, il controllo diventa verde
e **la compilazione si rompe** (`field face of struct PreParsedSubtables is private`). Nel lock cambiano anche tre
collegamenti fra crate già presenti (`hashbrown`, `getrandom`, `syn`): è la risoluzione di cargo, senza crate nuovi.

**Raccomandazione: il ramo minimo nella 0.34.1**, il resto di #18 nella 0.35. Il minimo chiude tutti gli avvisi senza
toccare il Cestino, le chiavi SSH e i colori in una release di correzione. Una volta in `main`, Dependabot dovrebbe
ridurre #18 a ciò che manca. Prima di prendere `trash` va misurato `bench_discard` con il Cestino vero su Windows
(`CTRLGIT_BENCH_SYSTEM_BIN=1`), prima e dopo: non l'ho fatto perché lascia i file nel Cestino del nodo.

## #12, `notify` 8.2.2 → 9.0.0

**Che cosa cambia.** È una major, ma le rotture (`paths_mut`, `Config` non più `Copy`, i debouncer, `MetaEvent`)
riguardano API che CtrlGit non usa: il solo file coinvolto è `watcher.rs`. Chiede Rust 1.91; noi siamo a 1.95. Una
dipendenza nuova, `xxhash-rust` (BSL-1.0, già ammessa). Di utile per noi ci sono errori più precisi su Windows e meno
lavoro su Linux quando spariscono cartelle osservate. Il 19/12 è uscita la 9.0.1, con correzioni per Linux e macOS.

**Perché la CI è rossa.** Gli avvisi sono quelli di `main` (il ramo è del 18/12). Windows: il test instabile.

**Che cosa costa.** Nessuna modifica al codice. Nel primo giro Linux è fallito
`e2e_a_cancelled_submodule_update_is_put_right_from_the_app`: dopo un annullamento c'era ancora l'`index.lock` di git.
Non si è ripetuto in due giri completi dei test delle librerie (2328 / 0 ciascuno) né in sei giri da solo. CtrlGit non
osserva la cartella git del submodule, quindi non vedo un legame con `notify`, ma non posso escluderlo.

**Raccomandazione: 0.35, direttamente alla 9.0.1.** Il rischio è basso, ma l'osservatore decide quando l'app si
aggiorna, e nessun avviso obbliga a cambiarlo in una release di correzione. Nel periodo d'uso di 4 settimane un
problema si vedrebbe. La 9.0.1 non è stata provata qui: va rifatta la suite.

## #11, `gix` 0.90 → 0.91

**Che cosa cambia.** Circa trenta sotto-crate, con diverse rotture di API. Le correzioni che contano per noi:

- **`working-tree-encoding`** (`gix-filter` 0.37). Provato con un test usa e getta che confronta CtrlGit con `git`:

  | Attributo | Oggi (`gix` 0.90, 0.34.0) | Con `gix` 0.91 |
  | :--- | :--- | :--- |
  | `UTF-16`, file big-endian con BOM | un file **non modificato** risulta modificato | uguale a git |
  | `UTF-16`, file little-endian con BOM | uguale a git | non riprovato |
  | `ISO-8859-1`, byte fra 0x80 e 0x9F | status e diff diversi da quelli di git | uguale a git |
  | `ISO-8859-1`, lettere accentate comuni | uguale a git | uguale a git |
  | `UTF-16LE` | uguale a git | uguale a git |

  Il primo caso conta su Windows: l'`iconv` distribuito con Git per Windows scrive `UTF-16` proprio in big-endian con
  BOM (provato sul nodo), quindi un file appena estratto da git risulterebbe subito modificato. Non l'ho provato con un
  checkout vero nell'app. Resta un attributo raro, ma viola la regola delle letture in process: uguali a git, oppure
  si passa a `git`.
- **Due status sbagliati in meno**: un submodule sostituito da un file (oggi compare anche una riga `??` di troppo) e un
  eseguibile sostituito da un link simbolico (oggi `M`, git dice `T`).
- **`/etc/gitconfig` assente** (`gix-path` 0.14.2): su Linux non parte più un `git config` per scoprirlo.

Dipendenze: 726 voci nel lock, 6 crate compilati in più; restano due versioni di `jiff` e di `parking_lot`. Licenze a
posto. Chiede Rust 1.95, che è già il nostro minimo.

**Perché la CI è rossa.** I job non sono mai partiti: *"The job was not started because recent account payments have
failed or your spending limit needs to be increased"*. Anche con Actions attivo però sarebbe rossa: non compila.

**Che cosa costa.** Le modifiche, pronte sul ramo `eval/gix091`:

- `inproc.rs`: sei punti meccanici (tipi e nomi cambiati);
- `Cargo.toml`, **ancora da fare**: le codifiche storiche (`windows-1252`, `ISO-8859-15`, `Shift_JIS`, `GBK`…) sono ora
  dietro le feature `encoding-western`, `encoding-legacy` e `encoding-asian`, che noi non attiviamo. Senza, il risultato
  resta giusto ma quelle letture passano a `git`, più lente. Da attivare, guardando quanto cresce il binario;
- `untracked_walk.rs`: **un cambio di comportamento da non perdere**. Con `gix-dir` 0.33 lo status salta in silenzio
  una cartella illeggibile e si limita a contarla. Oggi in quel caso CtrlGit passa la lettura a `git`; senza
  adattamento mostrerebbe uno status incompleto senza dirlo. L'ha intercettato il test
  `repo_refresh__an_unreadable_folder_is_named_by_the_walk`. Sul ramo il passaggio a `git` è ripristinato, ma il log
  non dice più **quale** cartella: lì ho allentato il test, e prima dell'unione si decide se recuperare il nome.

**Prestazioni.** Build release con le funzioni allineate a 64 byte, tre giri alternati prima/dopo, macchina scarica,
nodo Linux. Mediane dei tre giri:

| Misura | 0.90 | 0.91 |
| :--- | :--- | :--- |
| Status, 100 000 file (`files100k`) | 59,4 / 59,5 / 59,7 ms | 61,4 / 60,6 / 60,3 ms |
| Status, checkout sparso (`big-sparse`) | 25,9 / 26,0 / 25,9 ms | 26,5 / 26,5 / 26,4 ms |
| Status, 5 000 modifiche (`big-history`) | 32,3 / 33,1 / 34,1 ms | 33,4 / 33,3 / 33,0 ms |
| 150 000 commit del kernel, letti a pagine | 2,1 s | 2,1 s |
| Grafo di 30 000 commit fino in fondo | 525 / 527 / 530 ms | 506 / 508 / 518 ms |
| Aggiornamento a riposo, 5 000 modifiche | 43,6 / 44,1 / 44,5 ms | 43,9 / 45,1 / 44,2 ms |

I fotogrammi, il confronto di 5 000 file, il diff di 100 000 righe e la memoria sono uguali. Lo status su
100 000 file e sul checkout sparso peggiora dell'1–3 % (da 0,5 a 2 ms) in tutti e tre i giri; su `big-history` la
differenza cambia segno. La regola 0 della skill `performance` lo considera un
blocco: va accettato esplicitamente, oppure cercato. Le misure sono precedenti alla correzione della cartella
illeggibile, che aggiunge un solo confronto per ogni cartella di partenza. I tempi su Windows non sono misurati. Su
macOS la 0.91 limita lo status a tre thread: secondo gli autori costa meno CPU, ma può rallentare quando molti file
vanno riletti. Da misurare lì.

**Raccomandazione: 0.35, come primo lavoro.** Corregge un difetto vero e i numeri reggono, ma tocca il percorso più
caldo e ha appena mostrato di poter cambiare comportamento in silenzio: merita il periodo d'uso prima della 1.0, non
una release di correzione.

## #10, `merman` 0.10 → 0.11

**Che cosa cambia.** Soprattutto la riga di comando, i binding e l'esportazione, che non usiamo. Per l'anteprima
Markdown: identificatori dei flowchart accettati in più casi e niente falsi errori di limite sui diagrammi molto
grandi. Nessun crate nuovo da compilare, licenze a posto.

**Perché la CI è rossa.** Come #11: job mai partiti per il billing.

**Che cosa costa.** Nessuna modifica al codice. Undici diagrammi di prova (flowchart, sequenza, classi, stati, ER,
Gantt, torta, gitGraph, journey, timeline) danno SVG e immagini **identici byte per byte** alla 0.10; il disegno è
appena più rapido.

**Raccomandazione: non prenderla.** Non porta nulla che si veda, e nel frattempo sono uscite la 0.12 (temi rifatti)
e la 0.13. La PR si può chiudere quando si prende la 0.13.1.

### La 0.13.1 al posto della 0.11

Provata dopo, su richiesta di Matteo, sul ramo `eval/merman013`.

**Che cosa cambia.** La 0.13 legge i diagrammi come Mermaid 13 e cambia le impostazioni predefinite: un SVG
«compatto» al posto di quello di Mermaid 12, e un motore di layout nuovo (*Shoal*) al posto di Dagre. Il motore ELK,
l'unico sotto licenza EPL-2.0, non è più tra i predefiniti. Per l'anteprima Markdown porta soprattutto correzioni del
parser; i temi della 0.12 non cambiano nulla, perché i colori li passiamo noi uno per uno.

**Che cosa costa.** Il codice compila senza modifiche, ma così com'è **non disegna nessun diagramma**. Il nostro
codice chiede l'SVG adatto a `resvg` (`SvgPipeline::resvg_safe()`), e nella 0.13 quel percorso richiede la feature
`parity-svg`, che non è più tra le predefinite. Le due strade provate:

| Configurazione | Diagrammi disegnati (su 11) | Uguali alla 0.10 |
| :--- | :--- | :--- |
| feature di oggi, più `parity-svg` e `layout-dagre` | 11 | sì: 0 pixel diversi in 10, 18 pixel di antialiasing nelle classi |
| `layout-shoal` e `native-compact`, senza `resvg_safe` | 7: mancano classi, stati, ER e il flowchart orizzontale | no, altro disegno |

La prima è la strada giusta: un'aggiunta di due feature a una riga di `Cargo.toml`, nessun'altra modifica, disegni
uguali a oggi. La seconda chiederebbe di gestire i diagrammi che falliscono e di rivedere a occhio tutti gli altri.

- **Dipendenze**: 726 pacchetti nel `Cargo.lock` contro 720: ne escono 10 (`palette` con i suoi due,
  `roughr-merman`, `lalrpop-util` e altri cinque) e ne entrano 16 (15 crate in cui `merman` si è diviso, più
  `serde_path_to_error`). Licenze: MIT/Apache, più
  `merman-unicode-linebreak` solo Apache-2.0, come già oggi; `cargo about` senza errori.
- **cargo deny**: porta da sola serde 1.0.230 e serde_json 1.0.157; resta quel che il ramo minimo toglie comunque
  (`curve25519-dalek`, `owned_ttf_parser`, `pin-project-lite`).
- **Suite Linux**: 3648 superati, 0 falliti, 51 ignorati; clippy con `-D warnings` pulito. Windows non provato: `merman` e `resvg` sono puro Rust, senza codice per
  sistema.

**Deciso da Matteo il 21/12: 0.35, in fondo**, dopo gli altri aggiornamenti, con `parity-svg` e `layout-dagre`. Non è urgente:
nessun avviso di sicurezza riguarda `merman`, e il guadagno è stare su una versione mantenuta invece che tre minori
indietro. **Preso il 23/12** con una terza feature, `rough-svg`, e la lettura come Mermaid 12: con le due sole feature
alcuni diagrammi validi non si disegnavano più (roadmap, *La 0.35*, punto 4). Il passaggio a Shoal e all'SVG compatto è un lavoro a sé, da fare solo se i disegni ne guadagnano.

## Proposta e decisioni

Tutto deciso da Matteo il 21/12/2026. La 0.34.1 la prepara questa sessione; push, merge e `/release` restano alla
regia e a Matteo.

**0.34.1** (rischio basso):

1. il ramo minimo: 8 crate, solo `Cargo.lock`, *Dependencies* verde;
2. il test instabile su Windows, corretto nei test (sezione *Il test rosso su Windows*);
3. `working-tree-encoding`: quando un file cambiato ha l'attributo, lo stato e il suo diff si leggono con `git`
   (`WORKING_TREE_ENCODING` in `git/inproc.rs`, con due test che senza la correzione falliscono); si toglie con
   `gix` 0.91.

**0.35**, in quest'ordine, ognuno nel suo commit; è la voce *La 0.35* della roadmap:

1. `gix` 0.91, con le feature delle codifiche, il nome della cartella illeggibile e i tempi su Windows e macOS.
   L'1–3 % in più sullo stato su Linux è accettato, senza condizioni;
2. `notify` 9.0.1;
3. il resto di #18, dopo la misura del Cestino vero su Windows;
4. `merman` 0.13.1 con `parity-svg` e `layout-dagre`, al posto di #10;
5. I6 e I7, il resto, e la release da GitHub Actions con gli installer macOS.

Poi il periodo d'uso verso la 1.0.

**Da non prendere**: #10 (`merman` 0.11), superata dalla 0.13.1. In roadmap c'è anche `trash` non più mantenuto,
accanto a `chrono`.

## Come sono state fatte le prove

- Rami locali `eval/minimal`, `eval/compatible`, `eval/notify9`, `eval/gix091`, `eval/merman011`, `eval/merman013` (e
  `eval/merman013-shoal` per la seconda configurazione), nei worktree sotto
  `~/.cache/ctrlgit-eval/`; lì ci sono anche i log e i repository di benchmark. Nessuno è stato inviato.
- Suite completa `cargo test --workspace --locked --no-fail-fast` su Linux e, con `scripts/win.sh test`, sul nodo
  Windows. Benchmark: `bench_status`, `bench_history_walk`, `bench_graph`, `bench_workflows`, `bench_compare`.
- Una controrevisione indipendente ha ricontrollato numeri e affermazioni; le sue correzioni sono già nel testo.
- **Non provato**: i test su macOS; `merman` su Windows; il Cestino vero con `trash` 5.4.2; `notify` 9.0.1;
  le prestazioni di `gix` su Windows; gli aggiornamenti tutti insieme.
